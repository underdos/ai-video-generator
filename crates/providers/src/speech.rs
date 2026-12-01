//! Speech (ElevenLabs): voices one Line and reports when each word is
//! spoken, which drives Scene durations (ADR-0004) and Captions.

use crate::{Billed, BoxFuture, Media, ProviderError};

/// Voices Lines.
pub trait Speech: Send + Sync + 'static {
    fn speak<'a>(
        &'a self,
        request: &'a SpeechRequest,
    ) -> BoxFuture<'a, Result<Billed<Voiced>, ProviderError>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechRequest {
    pub text: String,
    /// The provider's voice id; empty for the provider's default voice.
    pub voice: String,
    /// ISO 639-1 code.
    pub language: String,
}

/// One voiced Line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voiced {
    pub audio: Media,
    /// Length of the audio, in milliseconds.
    pub duration_ms: u32,
    /// When each word is spoken, in order.
    pub words: Vec<WordTiming>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordTiming {
    pub word: String,
    pub start_ms: u32,
    pub end_ms: u32,
}
