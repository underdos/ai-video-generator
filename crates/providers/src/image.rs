//! Image generation (model chosen per Niche): stills and Character
//! References.
//!
//! A Niche's model id names its provider ([`crate::media_model::ModelId`]).
//! [`ImageRouter`] sends each request to that provider's adapter;
//! [`FalImages`] is the fal.ai adapter, [`GoogleImages`] the Google Gemini
//! one, [`RunwareImages`] the Runware one; `stand_in::StandInImages` is the
//! scriptable stand-in.

mod fal;
mod google;
mod runware;

pub use fal::FalImages;
pub use google::GoogleImages;
pub use runware::RunwareImages;

use std::sync::Arc;

use crate::media_model::{MediaProvider, ModelId, Routes};
use crate::{Billed, BoxFuture, Cost, Media, ProviderError};

/// Generates images.
pub trait ImageGenerator: Send + Sync + 'static {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>>;

    /// What [`ImageGenerator::generate`] would charge for `request`, from
    /// the adapter's configured prices. Shown before the Operator asks for
    /// an image.
    fn quote(&self, request: &ImageRequest) -> Cost;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRequest {
    /// What the image shows.
    pub prompt: String,
    /// The Niche's visual style, added to every prompt; may be empty.
    pub style: String,
    /// The provider's model id; empty for the default model.
    pub model: String,
    pub width: u32,
    pub height: u32,
    /// Character References the image must keep the Characters' looks
    /// from, in the order the prompt names them; empty for none.
    pub references: Vec<Media>,
}

impl ImageRequest {
    /// The prompt with the style added, as the model is asked.
    pub fn styled_prompt(&self) -> String {
        let prompt = self.prompt.trim();
        let style = self.style.trim();
        if style.is_empty() {
            prompt.to_owned()
        } else {
            format!("{prompt}\n\nStyle: {style}")
        }
    }
}

/// Sends each request to the adapter of the provider its model id names,
/// with the provider's own model id (`fal:fal-ai/flux-2` reaches the fal.ai
/// adapter as `fal-ai/flux-2`).
#[derive(Clone, Default)]
pub struct ImageRouter {
    routes: Routes<dyn ImageGenerator>,
}

impl ImageRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// `adapter` makes the images of `provider`'s models.
    pub fn with(mut self, provider: MediaProvider, adapter: Arc<dyn ImageGenerator>) -> Self {
        self.routes.insert(provider, adapter);
        self
    }

    fn route(
        &self,
        request: &ImageRequest,
    ) -> Result<(&Arc<dyn ImageGenerator>, ImageRequest), ProviderError> {
        let (adapter, id) = self.routes.route(&request.model, "image")?;
        Ok((
            adapter,
            ImageRequest {
                model: id.name().to_owned(),
                ..request.clone()
            },
        ))
    }
}

impl ImageGenerator for ImageRouter {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(async move {
            let (adapter, request) = self.route(request)?;
            adapter.generate(&request).await
        })
    }

    /// Zero for a model no adapter makes; such a request fails anyway.
    fn quote(&self, request: &ImageRequest) -> Cost {
        match self.route(request) {
            Ok((adapter, request)) => adapter.quote(&request),
            Err(_) => Cost::ZERO,
        }
    }
}

/// The list price of an image of the qualified `model`, `width`×`height`,
/// made from `references` Character References (0 for a plain still),
/// from the provider adapter's price table. `None` for an unknown model
/// provider. The model picker's estimates come from it.
pub fn list_price(model: &str, width: u32, height: u32, references: usize) -> Option<Cost> {
    let id = ModelId::parse(model)?;
    match id.provider() {
        MediaProvider::Fal => Some(fal::list_price(id.name(), width, height, references)),
        MediaProvider::Google => Some(google::list_price(id.name())),
        MediaProvider::Runware => Some(runware::list_price(id.name(), width, height, references)),
    }
}

/// The file extension of an image a provider returned: from its MIME type,
/// or from its first bytes when it has none.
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
