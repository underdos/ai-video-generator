//! The fal.ai image adapter, on the fal.ai queue (`crate::fal`): submit,
//! poll until the job is `COMPLETED`, fetch the result, then download the
//! image it names.
//!
//! fal.ai does not report a cost per job, so the adapter prices each image
//! from its own table of per-model prices (spec #1, Further Notes).

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use super::{ImageGenerator, ImageRequest};
use crate::fal::{FalQueue, aspect_ratio, data_uri};
use crate::keys::ProviderEndpoints;
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The model used when a request names none.
const DEFAULT_MODEL: &str = "fal-ai/flux-pro/v1.1";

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

/// The model that makes an image from Character References: whatever the
/// Niche's image model, a still with references is made by FLUX.1 Kontext
/// [max] multi, which takes several reference images (`image_urls`).
const REFERENCE_MODEL: Model = Model {
    id: "fal-ai/flux-pro/kontext/max/multi",
    sizing: Sizing::AspectRatio,
    price: Price::PerImage(Cost::from_cents(8)),
};

/// Any other model is sized in pixels and priced on the safe side.
const OTHER_MODEL: Model = Model {
    id: "",
    sizing: Sizing::Pixels,
    price: Price::PerMegapixel(Cost::from_cents(5)),
};

fn model_for(request: &ImageRequest) -> &'static Model {
    if request.references.is_empty() {
        model(model_id(request))
    } else {
        &REFERENCE_MODEL
    }
}

fn model(id: &str) -> &'static Model {
    MODELS
        .iter()
        .find(|model| model.id == id)
        .unwrap_or(&OTHER_MODEL)
}

/// The real adapter, on the fal.ai queue.
#[derive(Clone, Debug)]
pub struct FalImages {
    queue: FalQueue,
}

impl FalImages {
    /// Polls every second and gives a job five minutes.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            queue: FalQueue::new(
                endpoints,
                keys,
                Duration::from_secs(1),
                Duration::from_secs(300),
            ),
        }
    }

    /// How often a job's status is asked, and how long a job may take
    /// before the attempt counts as failed (retryably).
    pub fn with_polling(mut self, interval: Duration, deadline: Duration) -> Self {
        self.queue = self.queue.with_polling(interval, deadline);
        self
    }

    async fn run(&self, request: &ImageRequest) -> Result<Billed<Media>, ProviderError> {
        let model = model_for(request);
        let model_id = if request.references.is_empty() {
            model_id(request)
        } else {
            model.id
        };
        let mut body = json!({
            "prompt": request.styled_prompt(),
            "num_images": 1,
            "output_format": "png",
            "enable_safety_checker": true,
        });
        if !request.references.is_empty() {
            body["image_urls"] = request.references.iter().map(data_uri).collect();
        }
        match model.sizing {
            Sizing::Pixels => {
                body["image_size"] = json!({ "width": request.width, "height": request.height });
            }
            Sizing::AspectRatio => {
                body["aspect_ratio"] = json!(aspect_ratio(request.width, request.height));
            }
        }
        let result: JobResult = self.queue.run(model_id, &body, "image").await?;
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
        let bytes = self.queue.download(&image.url, "image").await?;
        Ok(Billed {
            value: Media {
                bytes,
                extension: extension(image.content_type.as_deref()),
            },
            provider: Provider::Fal,
            cost: price(model, request),
            estimate: None,
        })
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
        price(model_for(request), request)
    }
}

fn model_id(request: &ImageRequest) -> &str {
    if request.model.trim().is_empty() {
        DEFAULT_MODEL
    } else {
        request.model.trim()
    }
}

fn price(model: &Model, request: &ImageRequest) -> Cost {
    match model.price {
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
