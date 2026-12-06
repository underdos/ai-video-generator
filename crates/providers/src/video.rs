//! Video generation (model chosen per Niche): Motion Clips, each
//! made from a first frame (the Scene's still) and a prompt.
//!
//! Video models make clips of a few lengths, so a request says how
//! long the clip should play at least and the adapter asks for the
//! shortest length that covers it (or the model's longest). The Compositor
//! trims what is too long, and a Scene longer than the longest clip takes
//! several clips. Any audio track a model returns is left for the
//! Compositor to discard (US 70, 72).
//!
//! A Niche's model id names its provider ([`crate::media_model::ModelId`]).
//! [`VideoRouter`] sends each request to that provider's adapter;
//! [`FalVideo`] is the fal.ai adapter, [`GoogleVideo`] the Google Gemini
//! one; `stand_in::StandInVideo` is the scriptable stand-in.

mod fal;
mod google;

pub use fal::FalVideo;
pub use google::GoogleVideo;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use crate::media_model::{MediaProvider, ModelId};
use crate::{Billed, BoxFuture, Cost, Media, ProviderError};

/// Generates Motion Clips.
pub trait VideoGenerator: Send + Sync + 'static {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>>;

    /// What [`VideoGenerator::generate`] would charge for a clip of
    /// `model` playing at least `duration`, from the adapter's configured
    /// prices. The Video Budget estimate is built from it.
    fn quote(&self, model: &str, duration: Duration) -> Cost;

    /// The longest clip `model` makes in one call.
    fn longest_clip(&self, model: &str) -> Duration;
}

#[derive(Clone, PartialEq, Eq)]
pub struct VideoRequest {
    /// What happens in the clip.
    pub prompt: String,
    /// The Niche's visual style, added to every prompt; may be empty.
    pub style: String,
    /// The provider's model id; empty for the default model.
    pub model: String,
    /// The clip's first frame.
    pub image: Media,
    /// How long the clip should play at least.
    pub duration: Duration,
    /// The frame size of the Final Video; models pick their own resolution
    /// at this shape.
    pub width: u32,
    pub height: u32,
}

impl std::fmt::Debug for VideoRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoRequest")
            .field("prompt", &self.prompt)
            .field("style", &self.style)
            .field("model", &self.model)
            .field("image", &self.image)
            .field("duration", &self.duration)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

impl VideoRequest {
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
/// with the provider's own model id.
#[derive(Clone, Default)]
pub struct VideoRouter {
    adapters: HashMap<MediaProvider, Arc<dyn VideoGenerator>>,
}

impl VideoRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// `adapter` makes the clips of `provider`'s models.
    pub fn with(mut self, provider: MediaProvider, adapter: Arc<dyn VideoGenerator>) -> Self {
        self.adapters.insert(provider, adapter);
        self
    }

    fn route(&self, model: &str) -> Result<(&Arc<dyn VideoGenerator>, ModelId), ProviderError> {
        let id = ModelId::parse(model)
            .ok_or_else(|| ProviderError::fatal(format!("unknown video model {model:?}")))?;
        let adapter = self.adapters.get(&id.provider()).ok_or_else(|| {
            ProviderError::fatal(format!("no video adapter for {}", id.provider().title()))
        })?;
        Ok((adapter, id))
    }
}

impl VideoGenerator for VideoRouter {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(async move {
            let (adapter, id) = self.route(&request.model)?;
            let request = VideoRequest {
                model: id.name().to_owned(),
                ..request.clone()
            };
            adapter.generate(&request).await
        })
    }

    /// Zero for a model no adapter makes; such a request fails anyway.
    fn quote(&self, model: &str, duration: Duration) -> Cost {
        match self.route(model) {
            Ok((adapter, id)) => adapter.quote(id.name(), duration),
            Err(_) => Cost::ZERO,
        }
    }

    /// 5 s for a model no adapter makes.
    fn longest_clip(&self, model: &str) -> Duration {
        match self.route(model) {
            Ok((adapter, id)) => adapter.longest_clip(id.name()),
            Err(_) => Duration::from_secs(5),
        }
    }
}

/// The list price of a clip of the qualified `model` playing at least
/// `duration` (or its longest clip), from the provider adapter's price
/// table. `None` for an unknown model provider. The model picker's
/// estimates come from it.
pub fn list_price(model: &str, duration: Duration) -> Option<Cost> {
    let id = ModelId::parse(model)?;
    match id.provider() {
        MediaProvider::Fal => Some(fal::list_price(id.name(), duration)),
        MediaProvider::Google => Some(google::list_price(id.name(), duration)),
    }
}
