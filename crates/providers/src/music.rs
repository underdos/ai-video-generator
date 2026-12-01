//! Background Music: generated (ElevenLabs Music) or picked from the
//! Operator's local mood-tagged library.

use crate::{Billed, BoxFuture, Media, ProviderError};

/// Supplies a music bed.
pub trait MusicSource: Send + Sync + 'static {
    fn music<'a>(
        &'a self,
        request: &'a MusicRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicRequest {
    /// The Story's mood.
    pub mood: String,
    /// How long the music must last, in milliseconds. A shorter track is
    /// looped by the Compositor.
    pub duration_ms: u32,
}
