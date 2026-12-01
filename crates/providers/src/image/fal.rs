//! The fal.ai image adapter. fal.ai runs every image as an async job on its
//! queue: submit (`POST {queue}/{model}`), poll the returned status URL
//! until the job is `COMPLETED`, fetch the result from the response URL,
//! then download the image it names.
//!
//! fal.ai does not report a cost per job, so the adapter prices each image
//! from its own table of per-model prices (spec #1, Further Notes).

use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ImageGenerator, ImageRequest};
use crate::keys::{ProviderEndpoints, reason, redact};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The model used when a request names none.
const DEFAULT_MODEL: &str = "fal-ai/flux-pro/v1.1";

/// How long one HTTP call to fal.ai may take.
const TIMEOUT: Duration = Duration::from_secs(60);

/// How a model is told the image size.
#[derive(Debug, Clone, Copy)]
enum Sizing {
    /// `image_size: {width, height}`.
    Pixels,
    /// `aspect_ratio: "9:16"`; the model picks the resolution.
    AspectRatio,
}

/// What fal.ai charges for one image of a model.
#[derive(Debug, Clone, Copy)]
enum Price {
    /// Per megapixel, rounded up to whole megapixels.
    PerMegapixel(Cost),
    PerImage(Cost),
}

struct Model {
    id: &'static str,
    sizing: Sizing,
    price: Price,
}

/// fal.ai's list prices for the image models a Niche can choose.
const MODELS: [Model; 4] = [
    Model {
        id: "fal-ai/flux-pro/v1.1",
        sizing: Sizing::Pixels,
        price: Price::PerMegapixel(Cost::from_cents(4)),
    },
    Model {
        id: "fal-ai/flux-pro/v1.1-ultra",
        sizing: Sizing::AspectRatio,
        price: Price::PerImage(Cost::from_cents(6)),
    },
    Model {
        id: "fal-ai/flux/dev",
        sizing: Sizing::Pixels,
        price: Price::PerMegapixel(Cost::from_micros(25_000)),
    },
    Model {
        id: "fal-ai/flux/schnell",
        sizing: Sizing::Pixels,
        price: Price::PerMegapixel(Cost::from_micros(3_000)),
    },
];

/// Any other model is sized in pixels and priced on the safe side.
const OTHER_MODEL: Model = Model {
    id: "",
    sizing: Sizing::Pixels,
    price: Price::PerMegapixel(Cost::from_cents(5)),
};

fn model(id: &str) -> &'static Model {
    MODELS
        .iter()
        .find(|model| model.id == id)
        .unwrap_or(&OTHER_MODEL)
}

/// The real adapter, on the fal.ai queue.
#[derive(Clone)]
pub struct FalImages {
    client: reqwest::Client,
    queue: String,
    keys: Arc<dyn KeyStore>,
    poll_interval: Duration,
    deadline: Duration,
}

impl std::fmt::Debug for FalImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FalImages")
            .field("queue", &self.queue)
            .finish_non_exhaustive()
    }
}

impl FalImages {
    /// Polls every second and gives a job five minutes.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            queue: endpoints.fal_queue.trim_end_matches('/').to_owned(),
            keys,
            poll_interval: Duration::from_secs(1),
            deadline: Duration::from_secs(300),
        }
    }

    /// How often a job's status is asked, and how long a job may take
    /// before the attempt counts as failed (retryably).
    pub fn with_polling(mut self, interval: Duration, deadline: Duration) -> Self {
        self.poll_interval = interval;
        self.deadline = deadline;
        self
    }

    async fn run(&self, request: &ImageRequest) -> Result<Billed<Media>, ProviderError> {
        let key = self
            .keys
            .api_key(Provider::Fal)
            .await?
            .ok_or_else(|| ProviderError::fatal("no fal.ai API key is saved"))?;
        let model_id = if request.model.trim().is_empty() {
            DEFAULT_MODEL
        } else {
            request.model.trim()
        };
        if !valid_model_id(model_id) {
            return Err(ProviderError::fatal(format!(
                "fal.ai: {model_id:?} is not a model id"
            )));
        }
        let call = Call { key };

        let mut body = json!({
            "prompt": request.styled_prompt(),
            "num_images": 1,
            "output_format": "png",
            "enable_safety_checker": true,
        });
        match model(model_id).sizing {
            Sizing::Pixels => {
                body["image_size"] = json!({ "width": request.width, "height": request.height });
            }
            Sizing::AspectRatio => {
                body["aspect_ratio"] = json!(aspect_ratio(request.width, request.height));
            }
        }
        let submitted: Submitted = call
            .json(
                self.client
                    .post(format!("{}/{model_id}", self.queue))
                    .json(&body),
            )
            .await?;
        let status_url = self.on_queue(&submitted.status_url)?;
        let response_url = self.on_queue(&submitted.response_url)?;

        let started = tokio::time::Instant::now();
        loop {
            let status: JobStatus = call.json(self.client.get(status_url)).await?;
            match status.status.as_str() {
                "COMPLETED" => break,
                "IN_QUEUE" | "IN_PROGRESS" => {}
                other => {
                    return Err(ProviderError::fatal(format!(
                        "fal.ai: unexpected job status {other:?}"
                    )));
                }
            }
            if started.elapsed() >= self.deadline {
                return Err(ProviderError::retryable(format!(
                    "fal.ai: the image was not ready after {} s",
                    self.deadline.as_secs()
                )));
            }
            tokio::time::sleep(self.poll_interval).await;
        }

        let result: JobResult = call.json(self.client.get(response_url)).await?;
        if result.has_nsfw_concepts.first().copied().unwrap_or(false) {
            return Err(ProviderError::fatal(
                "fal.ai: the safety checker blocked the image",
            ));
        }
        let image = result
            .images
            .into_iter()
            .next()
            .ok_or_else(|| ProviderError::retryable("fal.ai: the job returned no image"))?;
        let bytes = self.download(&image.url).await?;
        Ok(Billed {
            value: Media {
                bytes,
                extension: extension(image.content_type.as_deref()),
            },
            provider: Provider::Fal,
            cost: price(model_id, request),
        })
    }

    /// `url` if it is on the fal.ai queue: the API key is only ever sent
    /// there.
    fn on_queue<'u>(&self, url: &'u str) -> Result<&'u str, ProviderError> {
        if url.starts_with(&format!("{}/", self.queue)) {
            Ok(url)
        } else {
            Err(ProviderError::fatal(
                "fal.ai: the job's status URL is not on the fal.ai queue",
            ))
        }
    }

    /// The finished image, from fal.ai's file storage (no key needed).
    async fn download(&self, url: &str) -> Result<Vec<u8>, ProviderError> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        if !status.is_success() {
            return Err(classify(
                status,
                "fal.ai: downloading the image failed".into(),
            ));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|error| request_failed(&error))?;
        Ok(bytes.to_vec())
    }
}

impl ImageGenerator for FalImages {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.run(request))
    }

    fn quote(&self, request: &ImageRequest) -> Cost {
        let model_id = if request.model.trim().is_empty() {
            DEFAULT_MODEL
        } else {
            request.model.trim()
        };
        price(model_id, request)
    }
}

/// One authenticated call to the queue.
struct Call {
    key: String,
}

impl Call {
    async fn json<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, ProviderError> {
        let response = request
            .header(reqwest::header::AUTHORIZATION, format!("Key {}", self.key))
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if !status.is_success() {
            let json: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let mut reason = reason(status, &json);
            if let Some(message) = json.pointer("/detail/0/msg").and_then(Value::as_str) {
                reason = format!("{reason}: {message}");
            }
            return Err(classify(
                status,
                format!("fal.ai: {}", redact(&reason, &self.key)),
            ));
        }
        serde_json::from_str(&body)
            .map_err(|_| ProviderError::retryable("fal.ai answered with an unexpected body"))
    }
}

/// A rate limit, timeout, or outage is worth retrying; anything else the
/// provider refused is not.
fn classify(status: StatusCode, message: String) -> ProviderError {
    if status == StatusCode::TOO_MANY_REQUESTS
        || status == StatusCode::REQUEST_TIMEOUT
        || status.is_server_error()
    {
        ProviderError::retryable(message)
    } else {
        ProviderError::fatal(message)
    }
}

fn request_failed(error: &reqwest::Error) -> ProviderError {
    let reason = if error.is_timeout() {
        "fal.ai did not answer in time"
    } else if error.is_connect() {
        "could not connect to fal.ai"
    } else {
        "the request to fal.ai failed"
    };
    ProviderError::retryable(reason)
}

/// Lower-case letters, digits, `-`, `_`, `.`, and `/` between segments.
fn valid_model_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('/').all(|segment| {
            !segment.is_empty()
                && segment != ".."
                && segment.chars().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.')
                })
        })
}

/// `9:16` for 1080×1920.
fn aspect_ratio(width: u32, height: u32) -> String {
    fn gcd(a: u32, b: u32) -> u32 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let divisor = gcd(width, height).max(1);
    format!("{}:{}", width / divisor, height / divisor)
}

fn price(model_id: &str, request: &ImageRequest) -> Cost {
    match model(model_id).price {
        Price::PerImage(cost) => cost,
        Price::PerMegapixel(cost) => {
            let pixels = u64::from(request.width) * u64::from(request.height);
            let megapixels = pixels.div_ceil(1_000_000).max(1);
            cost * i64::try_from(megapixels).unwrap_or(i64::MAX)
        }
    }
}

fn extension(content_type: Option<&str>) -> &'static str {
    match content_type {
        Some("image/jpeg") => "jpg",
        Some("image/webp") => "webp",
        _ => "png",
    }
}

/// `POST {queue}/{model}`; only the fields used here.
#[derive(Debug, Deserialize)]
struct Submitted {
    status_url: String,
    response_url: String,
}

#[derive(Debug, Deserialize)]
struct JobStatus {
    status: String,
}

#[derive(Debug, Deserialize)]
struct JobResult {
    #[serde(default)]
    images: Vec<JobImage>,
    #[serde(default)]
    has_nsfw_concepts: Vec<bool>,
}

#[derive(Debug, Deserialize)]
struct JobImage {
    url: String,
    #[serde(default)]
    content_type: Option<String>,
}
