//! The Runware image adapter: Seedream 5.5 and Seedream 5.0 Flash, one
//! `imageInference` task per still on the shared client
//! ([`crate::runware::Runware`]). A Character still goes to the same model
//! with its Character References as `inputs.referenceImages`, so a Niche on
//! Runware needs no other provider.
//!
//! The still comes back in the same call (`deliveryMethod: sync`) as base64,
//! which spares a second download that could fail after the still was paid
//! for; a URL or data URI in the answer is read too. A still Runware has not
//! finished within its 120 s sync wait comes back `processing` and is polled
//! by its `taskUUID` (`getResponse`), never sent again: a new task would be
//! billed a second time.
//!
//! The ledger records the `cost` Runware reports (`includeCost`); when an
//! answer has none, and for every estimate, the adapter's list prices. The
//! model ids, sizes, reference limits and prices were read from each
//! model's `schema.json` on 2026-12-07 (`docs/research/rewind-runware.md`
//! §2.3).

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};

use super::{ImageGenerator, ImageRequest, extension};
use crate::fal::data_uri;
use crate::keys::{AccountKey, ProviderEndpoints};
use crate::runware::{Runware, TaskResult};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The provider's name in errors.
const NAME: &str = Provider::Runware.name();

/// "List of reference images", `maxItems: 10` on both models: the first ten
/// are sent (the prompt names Characters in order).
const MAX_REFERENCES: usize = 10;

/// How a model prices one still.
#[derive(Debug, Clone, Copy)]
struct Model {
    /// The model's AIR, as a Niche's `runware:` id names it.
    air: &'static str,
    /// The price of one still by size: `(up to this many pixels, price)`,
    /// smallest first; a still above the last tier pays the last price.
    tiers: &'static [(u64, Cost)],
    /// What each reference image adds.
    per_reference: Cost,
}

/// The Runware image models a Niche can choose.
const MODELS: [Model; 2] = [
    // "$0.02 per image" up to 1.5K (2.61 MP), "$0.035" at 2K (to 4.63 MP),
    // "$0.079" above; "$0.008 per input image".
    Model {
        air: "bytedance:seedream@5.5",
        tiers: &[
            (2_610_000, Cost::from_micros(20_000)),
            (4_630_000, Cost::from_micros(35_000)),
            (8_290_000, Cost::from_micros(79_000)),
        ],
        per_reference: Cost::from_micros(8_000),
    },
    // "$0.0193 per image" (amount 0.01926), whatever the size. No
    // input-image rate is listed, so references are free.
    Model {
        air: "bytedance:seedream@5.0-flash",
        tiers: &[(8_290_000, Cost::from_micros(19_260))],
        per_reference: Cost::ZERO,
    },
];

impl Model {
    fn price(&self, width: u32, height: u32, references: usize) -> Cost {
        let pixels = u64::from(width) * u64::from(height);
        let still = self
            .tiers
            .iter()
            .find(|(most, _)| pixels <= *most)
            .or(self.tiers.last())
            .map_or(Cost::ZERO, |(_, price)| *price);
        let references = references.min(MAX_REFERENCES);
        #[allow(clippy::cast_possible_wrap)]
        let references = references as i64;
        still + self.per_reference * references
    }
}

fn model(air: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.air == air.trim())
}

/// The list price of a still of the model `air` at `width`×`height` made
/// from `references` Character References; zero for a model the adapter
/// refuses.
pub(super) fn list_price(air: &str, width: u32, height: u32, references: usize) -> Cost {
    model(air).map_or(Cost::ZERO, |model| model.price(width, height, references))
}

/// How often and how long a still past Runware's sync wait is polled.
#[derive(Debug, Clone, Copy)]
struct Polling {
    interval: Duration,
    deadline: Duration,
}

/// Polls every 3 s, for up to 5 minutes after the sync wait: Seedream
/// stills take about 20 s.
const POLLING: Polling = Polling {
    interval: Duration::from_secs(3),
    deadline: Duration::from_secs(300),
};

/// The real adapter.
#[derive(Clone, Debug)]
pub struct RunwareImages {
    runware: Runware,
    polling: Polling,
}

impl RunwareImages {
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            runware: Runware::new(endpoints, keys),
            polling: POLLING,
        }
    }

    /// Polls a still past the sync wait every `interval`, giving up after
    /// `deadline` (tests).
    pub fn with_polling(self, interval: Duration, deadline: Duration) -> Self {
        Self {
            polling: Polling { interval, deadline },
            ..self
        }
    }

    async fn run(&self, request: &ImageRequest) -> Result<Billed<Media>, ProviderError> {
        let model = model(&request.model).ok_or_else(|| {
            ProviderError::fatal(format!("{NAME}: {:?} is not an image model", request.model))
        })?;
        let references: Vec<String> = request
            .references
            .iter()
            .take(MAX_REFERENCES)
            .map(data_uri)
            .collect();
        let mut task = json!({
            "taskType": "imageInference",
            "model": model.air,
            "positivePrompt": request.styled_prompt(),
            "width": request.width,
            "height": request.height,
            "outputType": "base64Data",
            "deliveryMethod": "sync",
            "numberResults": 1,
        });
        if !references.is_empty() {
            task["inputs"] = json!({ "referenceImages": references });
        }
        let key = self.runware.key().await?;
        let mut result = self.runware.run(&key, task).await?;
        if is_processing(&result.data) {
            result = self.finished(&key, &result.task_uuid).await?;
        }
        let bytes = self.image(&key, &result.data).await?;
        let cost = result
            .cost
            .unwrap_or_else(|| model.price(request.width, request.height, references.len()));
        let extension = extension(None, &bytes);
        Ok(Billed::new(
            Media { bytes, extension },
            Provider::Runware,
            cost,
        ))
    }

    /// The task `task_uuid` once it is no longer processing.
    async fn finished(
        &self,
        key: &AccountKey,
        task_uuid: &str,
    ) -> Result<TaskResult, ProviderError> {
        let started = Instant::now();
        loop {
            tokio::time::sleep(self.polling.interval).await;
            let result = self.runware.response(key, task_uuid).await?;
            if !is_processing(&result.data) {
                return Ok(result);
            }
            if started.elapsed() >= self.polling.deadline {
                // Fatal: a retry would send the still again and pay twice.
                return Err(key.tag(ProviderError::fatal(format!(
                    "{NAME}: the still was not ready after {} s",
                    self.polling.deadline.as_secs()
                ))));
            }
        }
    }

    /// The still's bytes, from whichever form the answer carries it in.
    async fn image(&self, key: &AccountKey, data: &Value) -> Result<Vec<u8>, ProviderError> {
        let field = |name: &str| data.get(name).and_then(Value::as_str);
        let encoded = field("imageBase64Data").or_else(|| {
            field("imageDataURI").and_then(|uri| uri.split_once(',').map(|(_, data)| data))
        });
        if let Some(encoded) = encoded {
            return base64::engine::general_purpose::STANDARD
                .decode(encoded.trim())
                .map_err(|_| {
                    key.tag(ProviderError::retryable(format!(
                        "{NAME} answered with an image that is not base64"
                    )))
                });
        }
        match field("imageURL") {
            Some(url) => self
                .runware
                .download(url, "still")
                .await
                .map_err(|error| key.tag(error)),
            None => Err(key.tag(ProviderError::retryable(format!(
                "{NAME} answered without an image"
            )))),
        }
    }
}

/// Runware is still making the task's result.
fn is_processing(data: &Value) -> bool {
    data.get("status").and_then(Value::as_str) == Some("processing")
}

impl ImageGenerator for RunwareImages {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.run(request))
    }

    fn quote(&self, request: &ImageRequest) -> Cost {
        list_price(
            &request.model,
            request.width,
            request.height,
            request.references.len(),
        )
    }
}
