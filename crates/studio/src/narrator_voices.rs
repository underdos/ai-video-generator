//! Voices to pick from for a Niche's language (spec #1, US 13; spec #41,
//! US 12): each voice provider's voices, listed with the Operator's key
//! for that provider. Voices are stored with their provider
//! ([`VoiceId`]: `elevenlabs:<id>`, `azure:<name>`, `operator`).

use providers::voices::{Voice, VoiceCatalog, VoiceId, VoiceListError, VoiceProvider};

use crate::{Error, Language, Studio};

/// Why the voices could not be listed.
#[derive(Debug, thiserror::Error)]
pub enum NarratorVoicesError {
    /// No key is saved for the voice provider (or the master key cannot
    /// read it).
    #[error("no API key is saved for the voice provider")]
    NoApiKey,
    #[error(transparent)]
    Provider(#[from] VoiceListError),
    #[error(transparent)]
    Studio(#[from] Error),
}

/// One voice provider's voices in a picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceGroup {
    pub provider: VoiceProvider,
    pub state: VoiceGroupState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceGroupState {
    /// The provider's voices for the language (possibly none).
    Listed(Vec<Voice>),
    /// No key is saved for the provider: its voices are unavailable until
    /// one is entered in Settings.
    NoApiKey,
    /// The provider refused or could not be reached.
    Failed { retryable: bool },
}

impl Studio {
    /// The ElevenLabs voices that speak `language`.
    pub async fn narrator_voices(
        &self,
        language: Language,
    ) -> Result<Vec<Voice>, NarratorVoicesError> {
        self.provider_voices(VoiceProvider::ElevenLabs, language)
            .await
    }

    /// The voices of `provider` that speak `language`. The Operator's own
    /// voice is not listed: it is no provider's catalog.
    pub async fn provider_voices(
        &self,
        provider: VoiceProvider,
        language: Language,
    ) -> Result<Vec<Voice>, NarratorVoicesError> {
        let Some((key_provider, catalog)) = self.voice_catalog_of(provider) else {
            return Ok(Vec::new());
        };
        let credentials = self
            .credentials(key_provider)
            .await?
            .ok_or(NarratorVoicesError::NoApiKey)?;
        let voices = catalog
            .voices(&credentials, language.code())
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    %error,
                    provider = provider.slug(),
                    language = language.code(),
                    "listing voices failed"
                );
            })?;
        Ok(voices)
    }

    /// Every synthesised voice provider's voices for `language`, grouped
    /// by provider in picker order (ElevenLabs, then Azure Speech). A
    /// provider without a saved key is listed as unavailable.
    pub async fn voice_choices(&self, language: Language) -> Result<Vec<VoiceGroup>, Error> {
        let mut groups = Vec::new();
        for provider in VoiceProvider::SYNTHESISED {
            let state = match self.provider_voices(provider, language).await {
                Ok(voices) => VoiceGroupState::Listed(voices),
                Err(NarratorVoicesError::NoApiKey) => VoiceGroupState::NoApiKey,
                Err(NarratorVoicesError::Provider(error)) => VoiceGroupState::Failed {
                    retryable: error.is_retryable(),
                },
                Err(NarratorVoicesError::Studio(error)) => return Err(error),
            };
            groups.push(VoiceGroup { provider, state });
        }
        Ok(groups)
    }

    fn voice_catalog_of(
        &self,
        provider: VoiceProvider,
    ) -> Option<(crate::Provider, &dyn VoiceCatalog)> {
        let key_provider = provider.key_provider()?;
        let catalog = match provider {
            VoiceProvider::ElevenLabs => self.voice_catalog.as_ref(),
            VoiceProvider::Azure => self.azure_voice_catalog.as_ref(),
            VoiceProvider::Operator => return None,
        };
        Some((key_provider, catalog))
    }
}

/// A voice id as it is stored: with its provider (`elevenlabs:<id>`,
/// `azure:<name>`, `operator`). An id without a provider is an ElevenLabs
/// voice. `None` for an empty or unusable id.
pub(crate) fn qualified(id: &str) -> Option<String> {
    VoiceId::parse(id).map(|id| id.to_string())
}
