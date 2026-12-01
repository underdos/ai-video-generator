//! Narrator voices to pick from, listed from ElevenLabs for a Niche's
//! language (spec #1, US 13).

use providers::voices::{Voice, VoiceListError};

use crate::{Error, Language, Provider, Studio};

/// Why the voices could not be listed.
#[derive(Debug, thiserror::Error)]
pub enum NarratorVoicesError {
    /// No ElevenLabs API key is saved (or the master key cannot read it).
    #[error("no ElevenLabs API key is saved")]
    NoApiKey,
    #[error(transparent)]
    Provider(#[from] VoiceListError),
    #[error(transparent)]
    Studio(#[from] Error),
}

impl Studio {
    /// The ElevenLabs voices that speak `language`.
    pub async fn narrator_voices(
        &self,
        language: Language,
    ) -> Result<Vec<Voice>, NarratorVoicesError> {
        let key = self
            .api_key(Provider::ElevenLabs)
            .await?
            .ok_or(NarratorVoicesError::NoApiKey)?;
        let voices = self
            .voice_catalog
            .voices(key.expose(), language.code())
            .await
            .inspect_err(|error| {
                tracing::warn!(%error, language = language.code(), "listing voices failed");
            })?;
        Ok(voices)
    }
}
