//! The fal.ai image adapter, on the fal.ai queue (`crate::fal`): submit,
//! poll until the job is `COMPLETED`, fetch the result, then download the
//! image it names.
//!
//! fal.ai does not report a cost per job, so the adapter prices each image
//! from its own table of per-model prices (spec #1, Further Notes). The
//! prices were read from each model's fal.ai page on 2026-12-06 (see
//! `docs/research/image-video-providers.md`).

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use super::{ImageGenerator, ImageRequest};
use crate::fal::{FalQueue, data_uri};
use crate::keys::ProviderEndpoints;
use crate::media::aspect_ratio;
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The model used when a request names none.
const DEFAULT_MODEL: &str = "fal-ai/flux-pro/v1.1";

/// How a model is told the image size.
#[derive(Debug, Clone, Copy)]
enum Sizing {
    /// `image_size: {width, height}`.
    Pixels,
    /// `image_size: {width, height}` of at least this many pixels: the
    /// frame's shape, scaled up when it is smaller. The Compositor scales
    /// the image down to the frame.
    AtLeastPixels(u64),
    /// `aspect_ratio: "9:16"`; the model picks the resolution.
    AspectRatio,
}

/// What fal.ai charges for one image of a model.
#[derive(Debug, Clone, Copy)]
enum Price {
    /// Per megapixel of 1024×1024 pixels, rounded up to whole megapixels
    /// (fal bills a 1920×1080 image as 2 megapixels).
    PerMegapixel(Cost),
    PerImage(Cost),
}

/// The pixels fal.ai counts as one megapixel.
const MEGAPIXEL: u64 = 1024 * 1024;

struct Model {
    id: &'static str,
    sizing: Sizing,
    price: Price,
}

/// fal.ai's list prices for the image models a Niche can choose.
const MODELS: [Model; 5] = [
    Model {
        id: "fal-ai/flux-2",
        sizing: Sizing::Pixels,
        price: Price::PerMegapixel(Cost::from_micros(12_000)),
    },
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
/// Niche's fal.ai image model, a still with references is made by Seedream
/// 4.5 Edit, which takes up to [`MAX_REFERENCES`] reference images
/// (`image_urls`) and makes at least 2560×1440 pixels.
const REFERENCE_MODEL: Model = Model {
    id: "fal-ai/bytedance/seedream/v4.5/edit",
    sizing: Sizing::AtLeastPixels(2560 * 1440),
    price: Price::PerImage(Cost::from_cents(4)),
};

/// The most reference images [`REFERENCE_MODEL`] uses; fal.ai keeps only
/// the last ten of more, so the adapter keeps the first ten (the prompt
/// names Characters in order).
const MAX_REFERENCES: usize = 10;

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

/// What an image of `model_id` costs at `width`×`height`, made from
/// `references` Character References.
pub(super) fn list_price(model_id: &str, width: u32, height: u32, references: usize) -> Cost {
    let model_id = if model_id.trim().is_empty() {
        DEFAULT_MODEL
    } else {
        model_id.trim()
    };
    let model = if references == 0 {
        model(model_id)
    } else {
        &REFERENCE_MODEL
    };
    price(model, width, height)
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
            body["image_urls"] = request
                .references
                .iter()
                .take(MAX_REFERENCES)
                .map(data_uri)
                .collect();
        }
        match model.sizing {
            Sizing::Pixels => {
                body["image_size"] = json!({ "width": request.width, "height": request.height });
            }
            Sizing::AtLeastPixels(least) => {
                let (width, height) = at_least(request.width, request.height, least);
                body["image_size"] = json!({ "width": width, "height": height });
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
        Ok(Billed::new(
            Media {
                bytes,
                extension: extension(image.content_type.as_deref()),
            },
            Provider::Fal,
            price(model, request.width, request.height),
        ))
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
        price(model_for(request), request.width, request.height)
    }
}

fn model_id(request: &ImageRequest) -> &str {
    if request.model.trim().is_empty() {
        DEFAULT_MODEL
    } else {
        request.model.trim()
    }
}

fn price(model: &Model, width: u32, height: u32) -> Cost {
    match model.price {
        Price::PerImage(cost) => cost,
        Price::PerMegapixel(cost) => {
            let pixels = u64::from(width) * u64::from(height);
            let megapixels = pixels.div_ceil(MEGAPIXEL).max(1);
            cost * i64::try_from(megapixels).unwrap_or(i64::MAX)
        }
    }
}

/// `width`×`height` scaled up, keeping its shape, until it has at least
/// `least` pixels.
fn at_least(width: u32, height: u32, least: u64) -> (u32, u32) {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels >= least {
        return (width, height);
    }
    let scale = (least as f64 / pixels as f64).sqrt();
    let scaled = |side: u32| (f64::from(side) * scale).round() as u32;
    let (mut width, mut height) = (scaled(width), scaled(height));
    while u64::from(width) * u64::from(height) < least {
        if width <= height {
            width += 1;
        } else {
            height += 1;
        }
    }
    (width, height)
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
