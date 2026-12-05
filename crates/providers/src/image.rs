//! Image generation (fal.ai, model chosen per Niche): stills and Character
//! References.
//!
//! [`FalImages`] is the real adapter; `stand_in::StandInImages` is the
//! scriptable stand-in.

mod fal;

pub use fal::FalImages;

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
