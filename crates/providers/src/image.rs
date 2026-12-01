//! Image generation (fal.ai, model chosen per Niche): stills and Character
//! References.

use crate::{Billed, BoxFuture, Media, ProviderError};

/// Generates images.
pub trait ImageGenerator: Send + Sync + 'static {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>>;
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
}
