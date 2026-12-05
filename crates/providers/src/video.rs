//! Video generation (fal.ai, model chosen per Niche): Motion Clips, each
//! made from a first frame (the Scene's still) and a prompt.
//!
//! Video models make clips of a few fixed lengths, so a request says how
//! long the clip should play at least and the adapter asks for the
//! shortest length that covers it (or the model's longest). The Compositor
//! trims what is too long, and a Scene longer than the longest clip takes
//! several clips. Any audio track a model returns is left for the
//! Compositor to discard (US 70, 72).
//!
//! [`FalVideo`] is the real adapter; `stand_in::StandInVideo` is the
//! scriptable stand-in.

mod fal;

pub use fal::FalVideo;

use std::time::Duration;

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
