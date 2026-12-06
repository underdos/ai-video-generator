//! Provider API keys from the browser: the server functions behind the
//! Setup Wizard · API Keys (S1-03) and Pengaturan · API Keys (S1-04)
//! screens. Studio tests, encrypts, and masks; this module only translates.
//! The browser never receives a saved key, only its mask.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::components::IconName;

/// A provider whose key the Operator enters; mirrors `studio::Provider`
/// (the browser bundle cannot depend on Studio). Serialised as its slug.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyProvider {
    Anthropic,
    Fal,
    ElevenLabs,
    /// Azure Speech: a key and the region it works in.
    #[serde(rename = "azure")]
    AzureSpeech,
    YouTube,
    /// The Telegram bot token, on its own settings tab.
    Telegram,
    /// The Claude subscription token, on the Claude settings tab.
    #[serde(rename = "claude_subscription")]
    ClaudeSubscription,
}

impl KeyProvider {
    /// The value the browser posts in the `provider` field.
    pub fn slug(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "anthropic",
            KeyProvider::Fal => "fal",
            KeyProvider::ElevenLabs => "elevenlabs",
            KeyProvider::AzureSpeech => "azure",
            KeyProvider::YouTube => "youtube",
            KeyProvider::Telegram => "telegram",
            KeyProvider::ClaudeSubscription => "claude_subscription",
        }
    }

    /// Row title.
    pub fn title(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "Anthropic (Claude)",
            KeyProvider::Fal => "fal.ai",
            KeyProvider::ElevenLabs => "ElevenLabs",
            KeyProvider::AzureSpeech => "Azure Speech",
            KeyProvider::YouTube => "YouTube Data API",
            KeyProvider::Telegram => "Telegram Bot",
            KeyProvider::ClaudeSubscription => "Claude (langganan)",
        }
    }

    /// Name in messages ("Key ElevenLabs valid dan tersimpan").
    pub fn name(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "Anthropic",
            KeyProvider::Fal => "fal.ai",
            KeyProvider::ElevenLabs => "ElevenLabs",
            KeyProvider::AzureSpeech => "Azure Speech",
            KeyProvider::YouTube => "YouTube",
            KeyProvider::Telegram => "Telegram",
            KeyProvider::ClaudeSubscription => "Claude",
        }
    }

    /// What the studio uses the provider for.
    pub fn usage(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "Dipakai bila backend Claude = API key (lihat tab Claude)",
            KeyProvider::Fal => "Gambar & video generatif",
            KeyProvider::ElevenLabs => "Suara, musik, sound effect",
            KeyProvider::AzureSpeech => "Suara (gratis F0, 500 rb karakter/bulan)",
            KeyProvider::YouTube => "Sinyal tren",
            KeyProvider::Telegram => "Notifikasi & aksi gate",
            KeyProvider::ClaudeSubscription => "Riset, Story, Publish Kit, Quality Check",
        }
    }

    /// Productions cannot run without this key; the wizard waits for it.
    pub fn required(self) -> bool {
        // Claude runs on the subscription by default (ADR-0007), so the
        // Anthropic key is optional too.
        !matches!(
            self,
            KeyProvider::Anthropic
                | KeyProvider::YouTube
                | KeyProvider::Telegram
                | KeyProvider::ClaudeSubscription
                | KeyProvider::AzureSpeech
        )
    }

    /// The key works only in a region, entered with it (Azure Speech).
    pub fn needs_region(self) -> bool {
        self == KeyProvider::AzureSpeech
    }

    pub fn icon(self) -> IconName {
        match self {
            KeyProvider::Anthropic => IconName::Brain,
            KeyProvider::Fal => IconName::Image,
            KeyProvider::ElevenLabs => IconName::AudioLines,
            KeyProvider::AzureSpeech => IconName::Mic,
            KeyProvider::YouTube => IconName::Youtube,
            KeyProvider::Telegram => IconName::Send,
            KeyProvider::ClaudeSubscription => IconName::Brain,
        }
    }

    /// The key field's (visually hidden) label.
    pub fn field_label(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "API key Anthropic",
            KeyProvider::Fal => "API key fal.ai",
            KeyProvider::ElevenLabs => "API key ElevenLabs",
            KeyProvider::AzureSpeech => "Key Azure Speech",
            KeyProvider::YouTube => "API key YouTube",
            KeyProvider::Telegram => "Token bot Telegram",
            KeyProvider::ClaudeSubscription => "Token langganan Claude",
        }
    }

    /// The key field's element id (unique per page).
    pub fn field_id(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "api-key-anthropic",
            KeyProvider::Fal => "api-key-fal",
            KeyProvider::ElevenLabs => "api-key-elevenlabs",
            KeyProvider::AzureSpeech => "api-key-azure",
            KeyProvider::YouTube => "api-key-youtube",
            KeyProvider::Telegram => "api-key-telegram",
            KeyProvider::ClaudeSubscription => "api-key-claude-subscription",
        }
    }
}

#[cfg(feature = "ssr")]
impl From<studio::Provider> for KeyProvider {
    fn from(provider: studio::Provider) -> Self {
        match provider {
            studio::Provider::Anthropic => KeyProvider::Anthropic,
            studio::Provider::Fal => KeyProvider::Fal,
            studio::Provider::ElevenLabs => KeyProvider::ElevenLabs,
            studio::Provider::AzureSpeech => KeyProvider::AzureSpeech,
            studio::Provider::YouTube => KeyProvider::YouTube,
            studio::Provider::Telegram => KeyProvider::Telegram,
            studio::Provider::ClaudeSubscription => KeyProvider::ClaudeSubscription,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<KeyProvider> for studio::Provider {
    fn from(provider: KeyProvider) -> Self {
        match provider {
            KeyProvider::Anthropic => studio::Provider::Anthropic,
            KeyProvider::Fal => studio::Provider::Fal,
            KeyProvider::ElevenLabs => studio::Provider::ElevenLabs,
            KeyProvider::AzureSpeech => studio::Provider::AzureSpeech,
            KeyProvider::YouTube => studio::Provider::YouTube,
            KeyProvider::Telegram => studio::Provider::Telegram,
            KeyProvider::ClaudeSubscription => studio::Provider::ClaudeSubscription,
        }
    }
}

/// One provider's key as the browser sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiKeyView {
    pub provider: KeyProvider,
    /// `None` when no key is saved.
    pub saved: Option<SavedKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedKey {
    /// `••••••••` and the key's last four characters.
    pub masked: String,
    pub quota_used_percent: Option<u8>,
    /// Quota use is high enough to warn about.
    pub quota_warning: bool,
    /// The region the key works in (Azure Speech), shown in the title.
    #[serde(default)]
    pub region: Option<String>,
}

#[cfg(feature = "ssr")]
impl From<studio::ApiKeyStatus> for ApiKeyView {
    fn from(status: studio::ApiKeyStatus) -> Self {
        let quota_warning = status.quota_warning();
        let saved = match status.state {
            studio::ApiKeyState::Empty => None,
            studio::ApiKeyState::Saved {
                masked,
                quota_used_percent,
                region,
            } => Some(SavedKey {
                masked,
                quota_used_percent,
                quota_warning,
                region,
            }),
        };
        Self {
            provider: status.provider.into(),
            saved,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveApiKeyOutcome {
    /// The provider accepted the key; it is saved encrypted.
    Saved(ApiKeyView),
    Empty,
    /// The provider needs a region with the key and none (or not a region
    /// name) was given.
    Region,
    /// The provider refused the key, with its reason (e.g. `401 Unauthorized`).
    Rejected {
        reason: String,
    },
    /// The provider could not be reached; nothing was saved.
    Unavailable {
        reason: String,
    },
}

/// Every provider's key status: `POST /api/api-keys`.
#[server(endpoint = "api-keys")]
pub async fn list_api_keys() -> Result<Vec<ApiKeyView>, ServerFnError> {
    let statuses = studio()?.api_keys().await.map_err(internal)?;
    Ok(statuses.into_iter().map(ApiKeyView::from).collect())
}

/// Tests and saves one key (with its region, for Azure Speech):
/// `POST /api/api-keys/save`.
#[server(endpoint = "api-keys/save")]
pub async fn save_api_key(
    provider: KeyProvider,
    key: String,
    #[server(default)] region: Option<String>,
) -> Result<SaveApiKeyOutcome, ServerFnError> {
    use studio::SaveApiKeyError;

    let region = region.filter(|region| !region.trim().is_empty());
    match studio()?
        .save_api_key_in_region(provider.into(), &key, region.as_deref())
        .await
    {
        Ok(status) => Ok(SaveApiKeyOutcome::Saved(status.into())),
        Err(SaveApiKeyError::Empty) => Ok(SaveApiKeyOutcome::Empty),
        Err(SaveApiKeyError::Region) => Ok(SaveApiKeyOutcome::Region),
        Err(SaveApiKeyError::Rejected { reason }) => Ok(SaveApiKeyOutcome::Rejected { reason }),
        Err(SaveApiKeyError::ProviderUnavailable { reason }) => {
            Ok(SaveApiKeyOutcome::Unavailable { reason })
        }
        Err(SaveApiKeyError::Studio(error)) => Err(internal(error)),
    }
}

/// The mask the server will show, computed in the browser for the key being
/// tested (`••••••••` plus the last four characters of a long enough key).
pub fn mask(key: &str) -> String {
    let key = key.trim();
    let count = key.chars().count();
    if count < 12 {
        return "••••••••".to_owned();
    }
    let last_four: String = key.chars().skip(count - 4).collect();
    format!("••••••••{last_four}")
}
