//! The Google Gemini image adapter: Nano Banana 2
//! (`gemini-3.1-flash-image`) on the Interactions endpoint
//! (`crate::google`). One interaction per still; Character References go in
//! as extra `image` parts, so a Character still is made by the same model.
//!
//! A model id names its output size: `gemini-3.1-flash-image@1K` or
//! `@0.5K` (no size is 1K). Google returns a still smaller than the frame
//! (768×1376 at 1K, 384×688 at 0.5K, for 9:16); the Compositor scales it
//! up to the frame like any other still.
//!
//! Google prices an image by its size whatever the prompt, so the adapter
//! prices each still from its own table of Google's list prices, read from
//! the model's page on 2026-12-06. The prices hold even when the Google
//! Developer Program credit pays (spec #54, US 14). Reference images add a
//! few input tokens, which the table leaves out.

use std::sync::Arc;

use serde_json::json;

use super::{ImageGenerator, ImageRequest};
use crate::fal::aspect_ratio;
use crate::google::{Interactions, NAME, image_part};
use crate::keys::ProviderEndpoints;
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// Nano Banana 2, the only Google image model a Niche can choose.
const MODEL: &str = "gemini-3.1-flash-image";

/// The output sizes a Niche can choose, as Google names them (uppercase:
/// Google rejects `1k`), with their list price per image.
const SIZES: [(&str, Cost); 2] = [
    ("1K", Cost::from_micros(67_000)),
    ("0.5K", Cost::from_micros(45_000)),
];

/// The size of a model id without one.
const DEFAULT_SIZE: &str = "1K";

/// "Up to 4 images of characters to maintain character consistency": the
/// first four references are sent (the prompt names Characters in order).
const MAX_REFERENCES: usize = 4;

/// Nano Banana 2 at one output size.
#[derive(Debug, Clone, Copy)]
struct Variant {
    size: &'static str,
    price: Cost,
}

/// The variant a model id (without its provider) names, or `None` when
/// it is not one a Niche can choose.
fn variant(model_id: &str) -> Option<Variant> {
    let (model, size) = match model_id.trim().split_once('@') {
        Some((model, size)) => (model, size),
        None => (model_id.trim(), DEFAULT_SIZE),
    };
    if model != MODEL {
        return None;
    }
    SIZES
        .iter()
        .find(|(name, _)| *name == size)
        .map(|&(size, price)| Variant { size, price })
}

/// What an image of `model_id` costs; zero for one the adapter refuses.
/// References and pixel size do not change it.
pub(super) fn list_price(model_id: &str) -> Cost {
    variant(model_id).map_or(Cost::ZERO, |variant| variant.price)
}

/// The real adapter.
#[derive(Clone, Debug)]
pub struct GoogleImages {
    interactions: Interactions,
}

impl GoogleImages {
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            interactions: Interactions::new(endpoints, keys),
        }
    }

    async fn run(&self, request: &ImageRequest) -> Result<Billed<Media>, ProviderError> {
        let variant = variant(&request.model).ok_or_else(|| {
            ProviderError::fatal(format!("{NAME}: {:?} is not an image model", request.model))
        })?;
        let mut input = vec![json!({ "type": "text", "text": request.styled_prompt() })];
        input.extend(
            request
                .references
                .iter()
                .take(MAX_REFERENCES)
                .map(image_part),
        );
        let body = json!({
            "model": MODEL,
            "input": input,
            "response_format": {
                "type": "image",
                "aspect_ratio": aspect_ratio(request.width, request.height),
                "image_size": variant.size,
            },
        });
        let interaction = self.interactions.create(&body).await?;
        let Some(image) = interaction.output("image")? else {
            let said = interaction.text();
            let message = if said.is_empty() {
                format!("{NAME}: the interaction returned no image")
            } else {
                format!("{NAME}: the interaction returned no image: {said}")
            };
            return Err(ProviderError::retryable(message));
        };
        let extension = extension(image.mime_type.as_deref(), &image.bytes);
        Ok(Billed::new(
            Media {
                bytes: image.bytes,
                extension,
            },
            Provider::Google,
            variant.price,
        ))
    }
}

impl ImageGenerator for GoogleImages {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.run(request))
    }

    fn quote(&self, request: &ImageRequest) -> Cost {
        list_price(&request.model)
    }
}

/// The file extension of an image Google returned: from its MIME type, or
/// from its first bytes when it has none (Google's docs do not say which
/// format a still comes in by default).
fn extension(mime_type: Option<&str>, bytes: &[u8]) -> &'static str {
    match mime_type {
        Some("image/png") => "png",
        Some("image/jpeg") => "jpg",
        Some("image/webp") => "webp",
        _ if bytes.starts_with(b"\xff\xd8\xff") => "jpg",
        _ if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => "webp",
        _ => "png",
    }
}
