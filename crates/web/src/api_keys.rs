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
    /// Google Gemini: Nano Banana 2 stills and Omni Flash Motion Clips.
    Google,
    /// Runware: Seedream stills, Seedance and Kling Motion Clips.
    Runware,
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
    /// LLM Custom: the Operator's own OpenAI-compatible endpoint, with a
    /// base URL, a model and an optional API key.
    #[serde(rename = "custom_llm")]
    CustomLlm,
}

impl KeyProvider {
    /// The value the browser posts in the `provider` field.
    pub fn slug(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "anthropic",
            KeyProvider::Fal => "fal",
            KeyProvider::Google => "google",
            KeyProvider::Runware => "runware",
            KeyProvider::ElevenLabs => "elevenlabs",
            KeyProvider::AzureSpeech => "azure",
            KeyProvider::YouTube => "youtube",
            KeyProvider::Telegram => "telegram",
            KeyProvider::ClaudeSubscription => "claude_subscription",
            KeyProvider::CustomLlm => "custom_llm",
        }
    }

    /// Row title.
    pub fn title(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "Anthropic (Claude)",
            KeyProvider::Fal => "fal.ai",
            KeyProvider::Google => "Google Gemini",
            KeyProvider::Runware => "Runware",
            KeyProvider::ElevenLabs => "ElevenLabs",
            KeyProvider::AzureSpeech => "Azure Speech",
            KeyProvider::YouTube => "YouTube Data API",
            KeyProvider::Telegram => "Telegram Bot",
            KeyProvider::ClaudeSubscription => "Claude (langganan)",
            KeyProvider::CustomLlm => "LLM Custom",
        }
    }

    /// Name in messages ("Key ElevenLabs valid dan tersimpan"): the
    /// browser's copy of `studio::Provider::name` (a test keeps them
    /// equal).
    pub fn name(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "Anthropic",
            KeyProvider::Fal => "fal.ai",
            KeyProvider::Google => "Google Gemini",
            KeyProvider::Runware => "Runware",
            KeyProvider::ElevenLabs => "ElevenLabs",
            KeyProvider::AzureSpeech => "Azure Speech",
            KeyProvider::YouTube => "YouTube",
            KeyProvider::Telegram => "Telegram",
            KeyProvider::ClaudeSubscription => "Claude",
            KeyProvider::CustomLlm => "LLM Custom",
        }
    }

    /// What the studio uses the provider for.
    pub fn usage(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "Dipakai bila backend Claude = API key (lihat tab Claude)",
            KeyProvider::Fal => "Gambar & video generatif",
            KeyProvider::Google => {
                "Gambar & Motion Clip (Nano Banana 2, Omni Flash) · kredit Google AI Pro $10/bln"
            }
            KeyProvider::Runware => {
                "Gambar (Seedream) & Motion Clip (Seedance, Kling) · saldo prabayar"
            }
            KeyProvider::ElevenLabs => "Suara, musik, sound effect",
            KeyProvider::AzureSpeech => "Suara (gratis F0, 500 rb karakter/bulan)",
            KeyProvider::YouTube => "Sinyal tren",
            KeyProvider::Telegram => "Notifikasi & aksi gate",
            KeyProvider::ClaudeSubscription => "Riset, Story, Publish Kit, Quality Check",
            KeyProvider::CustomLlm => {
                "Model bahasa di server Anda (OpenAI-compatible) · untuk Penulisan & Quality Check"
            }
        }
    }

    /// What the Operator should know about the provider's account, shown
    /// under its account group (S8-01 `z6mJKQ`).
    pub fn note(self) -> Option<&'static str> {
        match self {
            KeyProvider::Runware => Some(
                "Top-up mulai $20. Workspace tanpa aktivitas 6 bulan kehilangan API key-nya — buat key baru di runware.ai bila itu terjadi.",
            ),
            _ => None,
        }
    }

    /// Productions cannot run without this key; the wizard waits for it.
    pub fn required(self) -> bool {
        // Claude runs on the subscription by default (ADR-0007), so the
        // Anthropic key is optional too.
        !matches!(
            self,
            KeyProvider::Anthropic
                | KeyProvider::Google
                | KeyProvider::Runware
                | KeyProvider::YouTube
                | KeyProvider::Telegram
                | KeyProvider::ClaudeSubscription
                | KeyProvider::AzureSpeech
                | KeyProvider::CustomLlm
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
            KeyProvider::Google => IconName::Sparkles,
            KeyProvider::Runware => IconName::Zap,
            KeyProvider::ElevenLabs => IconName::AudioLines,
            KeyProvider::AzureSpeech => IconName::Mic,
            KeyProvider::YouTube => IconName::Youtube,
            KeyProvider::Telegram => IconName::Send,
            KeyProvider::ClaudeSubscription => IconName::Brain,
            KeyProvider::CustomLlm => IconName::Server,
        }
    }

    /// What the Operator pastes for an account, in a sentence: `API key`,
    /// or `token` for the Claude subscription and the Telegram bot.
    pub fn secret_noun(self) -> &'static str {
        match self {
            KeyProvider::Telegram | KeyProvider::ClaudeSubscription => "token",
            _ => "API key",
        }
    }

    /// The secret field's label in an account form.
    pub fn account_secret_label(self) -> &'static str {
        match self {
            KeyProvider::Telegram => "Token bot",
            KeyProvider::ClaudeSubscription => "Token langganan",
            _ => "API key",
        }
    }

    /// The key field's (visually hidden) label.
    pub fn field_label(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "API key Anthropic",
            KeyProvider::Fal => "API key fal.ai",
            KeyProvider::Google => "API key Google Gemini",
            KeyProvider::Runware => "API key Runware",
            KeyProvider::ElevenLabs => "API key ElevenLabs",
            KeyProvider::AzureSpeech => "Key Azure Speech",
            KeyProvider::YouTube => "API key YouTube",
            KeyProvider::Telegram => "Token bot Telegram",
            KeyProvider::ClaudeSubscription => "Token langganan Claude",
            KeyProvider::CustomLlm => "API key LLM Custom",
        }
    }

    /// What the studio uses the provider for, inside a sentence
    /// ("1 akun · Utama · gambar & video generatif").
    pub fn usage_inline(self) -> String {
        let usage = self.usage();
        let mut chars = usage.chars();
        match chars.next() {
            Some(first) => first.to_lowercase().chain(chars).collect(),
            None => String::new(),
        }
    }

    /// Element ids of the account form's fields (one form per provider is
    /// open at a time): name, key, region.
    pub fn account_field_ids(self) -> (&'static str, &'static str, &'static str) {
        match self {
            KeyProvider::Anthropic => (
                "account-label-anthropic",
                "account-key-anthropic",
                "account-region-anthropic",
            ),
            KeyProvider::Fal => ("account-label-fal", "account-key-fal", "account-region-fal"),
            KeyProvider::Google => (
                "account-label-google",
                "account-key-google",
                "account-region-google",
            ),
            KeyProvider::Runware => (
                "account-label-runware",
                "account-key-runware",
                "account-region-runware",
            ),
            KeyProvider::ElevenLabs => (
                "account-label-elevenlabs",
                "account-key-elevenlabs",
                "account-region-elevenlabs",
            ),
            KeyProvider::AzureSpeech => (
                "account-label-azure",
                "account-key-azure",
                "account-region-azure",
            ),
            KeyProvider::YouTube => (
                "account-label-youtube",
                "account-key-youtube",
                "account-region-youtube",
            ),
            KeyProvider::Telegram => (
                "account-label-telegram",
                "account-key-telegram",
                "account-region-telegram",
            ),
            KeyProvider::ClaudeSubscription => (
                "account-label-claude-subscription",
                "account-key-claude-subscription",
                "account-region-claude-subscription",
            ),
            KeyProvider::CustomLlm => (
                "account-label-custom-llm",
                "account-key-custom-llm",
                "account-region-custom-llm",
            ),
        }
    }

    /// The new account form's key placeholder: how the provider's keys
    /// start, where that helps (S7-01 `XOxke`).
    pub fn key_placeholder(self) -> &'static str {
        match self {
            KeyProvider::Google => "AIza…",
            KeyProvider::CustomLlm => "sk-…",
            _ => "Tempel API key…",
        }
    }

    /// The key field's element id (unique per page).
    pub fn field_id(self) -> &'static str {
        match self {
            KeyProvider::Anthropic => "api-key-anthropic",
            KeyProvider::Fal => "api-key-fal",
            KeyProvider::Google => "api-key-google",
            KeyProvider::Runware => "api-key-runware",
            KeyProvider::ElevenLabs => "api-key-elevenlabs",
            KeyProvider::AzureSpeech => "api-key-azure",
            KeyProvider::YouTube => "api-key-youtube",
            KeyProvider::Telegram => "api-key-telegram",
            KeyProvider::ClaudeSubscription => "api-key-claude-subscription",
            KeyProvider::CustomLlm => "api-key-custom-llm",
        }
    }
}

#[cfg(feature = "ssr")]
impl From<studio::Provider> for KeyProvider {
    fn from(provider: studio::Provider) -> Self {
        match provider {
            studio::Provider::Anthropic => KeyProvider::Anthropic,
            studio::Provider::Fal => KeyProvider::Fal,
            studio::Provider::Google => KeyProvider::Google,
            studio::Provider::Runware => KeyProvider::Runware,
            studio::Provider::ElevenLabs => KeyProvider::ElevenLabs,
            studio::Provider::AzureSpeech => KeyProvider::AzureSpeech,
            studio::Provider::YouTube => KeyProvider::YouTube,
            studio::Provider::Telegram => KeyProvider::Telegram,
            studio::Provider::ClaudeSubscription => KeyProvider::ClaudeSubscription,
            studio::Provider::CustomLlm => KeyProvider::CustomLlm,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<KeyProvider> for studio::Provider {
    fn from(provider: KeyProvider) -> Self {
        match provider {
            KeyProvider::Anthropic => studio::Provider::Anthropic,
            KeyProvider::Fal => studio::Provider::Fal,
            KeyProvider::Google => studio::Provider::Google,
            KeyProvider::Runware => studio::Provider::Runware,
            KeyProvider::ElevenLabs => studio::Provider::ElevenLabs,
            KeyProvider::AzureSpeech => studio::Provider::AzureSpeech,
            KeyProvider::YouTube => studio::Provider::YouTube,
            KeyProvider::Telegram => studio::Provider::Telegram,
            KeyProvider::ClaudeSubscription => studio::Provider::ClaudeSubscription,
            KeyProvider::CustomLlm => studio::Provider::CustomLlm,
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

/// One Provider Account as the browser sees it (spec #54, US 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountView {
    pub id: i64,
    /// The Operator's name for it, e.g. `Utama` or `Kantor`.
    pub label: String,
    /// Every call to the provider uses this account.
    pub active: bool,
    /// `••••••••` and the key's last four characters; `None` when the
    /// server's master key cannot read the key (it must be replaced).
    pub masked: Option<String>,
    pub quota_used_percent: Option<u8>,
    pub quota_warning: bool,
    /// The region the key works in (Azure Speech).
    pub region: Option<String>,
    /// When it was added, e.g. `5 Des 2026`.
    pub added: String,
    /// An LLM Custom account's server, e.g. `http://10.0.0.5:8000/v1`.
    #[serde(default)]
    pub base_url: Option<String>,
    /// An LLM Custom account's model.
    #[serde(default)]
    pub model: Option<String>,
    /// An LLM Custom account saved without an API key.
    #[serde(default)]
    pub keyless: bool,
}

/// A provider's accounts, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderAccountsView {
    pub provider: KeyProvider,
    pub accounts: Vec<AccountView>,
}

impl ProviderAccountsView {
    /// The account every call uses.
    pub fn active(&self) -> Option<&AccountView> {
        active_account(&self.accounts)
    }
}

/// The account of `accounts` every call uses.
pub fn active_account(accounts: &[AccountView]) -> Option<&AccountView> {
    accounts.iter().find(|account| account.active)
}

impl AccountView {
    /// The account's key in the shape of a single-key row.
    pub fn saved_key(&self) -> Option<SavedKey> {
        self.masked.as_ref().map(|masked| SavedKey {
            masked: masked.clone(),
            quota_used_percent: self.quota_used_percent,
            quota_warning: self.quota_warning,
            region: self.region.clone(),
        })
    }
}

/// What became of a Provider Account command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountOutcome {
    /// Done; the provider's accounts as they are now.
    Done(ProviderAccountsView),
    /// No key was given.
    Empty,
    /// The provider needs a region with the key and none (or not a region
    /// name) was given.
    Region,
    LabelMissing,
    /// The name is longer than `max` characters
    /// (`studio::ACCOUNT_LABEL_MAX_CHARS`).
    LabelTooLong {
        max: usize,
    },
    /// Another account of the provider has this name.
    LabelTaken,
    /// The provider refused the key, with its reason; nothing was saved.
    Rejected {
        reason: String,
    },
    /// The provider could not be reached; nothing was saved.
    Unavailable {
        reason: String,
    },
    /// The account is gone (deleted elsewhere).
    NotFound,
    /// The active account cannot be deleted while others exist.
    ActiveAccountInUse,
    /// The provider keeps a single account (the Telegram bot).
    SingleAccount,
    /// The LLM Custom base URL is not an `http`/`https` URL.
    BaseUrl,
    /// The LLM Custom account has no model name.
    ModelEmpty,
    /// The LLM Custom server does not list `model`; it has `available`.
    ModelMissing {
        model: String,
        available: Vec<String>,
    },
    /// The LLM Custom server does not answer through a JSON schema.
    NoJsonSchema {
        reason: String,
    },
    /// The last LLM Custom account can't be deleted while Penulisan or
    /// Quality Check uses LLM Custom.
    LanguageModelInUse,
}

#[cfg(feature = "ssr")]
pub(crate) fn account_view(account: studio::ProviderAccount) -> AccountView {
    let quota_warning = account.quota_warning();
    AccountView {
        id: account.id.get(),
        label: account.label,
        active: account.active,
        masked: account.masked,
        quota_used_percent: account.quota_used_percent,
        quota_warning,
        region: account.region,
        added: crate::server::wib_date(account.created_at),
        base_url: account.base_url,
        model: account.model,
        keyless: account.keyless,
    }
}

#[cfg(feature = "ssr")]
async fn accounts_of(provider: KeyProvider) -> Result<ProviderAccountsView, ServerFnError> {
    let accounts = studio()?
        .provider_accounts(provider.into())
        .await
        .map_err(internal)?;
    Ok(ProviderAccountsView {
        provider,
        accounts: accounts.into_iter().map(account_view).collect(),
    })
}

/// The outcome of a command on `provider`'s accounts.
#[cfg(feature = "ssr")]
async fn outcome<T>(
    provider: KeyProvider,
    result: Result<T, studio::ProviderAccountError>,
) -> Result<AccountOutcome, ServerFnError> {
    use studio::ProviderAccountError as E;
    Ok(match result {
        Ok(_) => AccountOutcome::Done(accounts_of(provider).await?),
        Err(E::Empty) => AccountOutcome::Empty,
        Err(E::Region) => AccountOutcome::Region,
        Err(E::LabelMissing) => AccountOutcome::LabelMissing,
        Err(E::LabelTooLong) => AccountOutcome::LabelTooLong {
            max: studio::ACCOUNT_LABEL_MAX_CHARS,
        },
        Err(E::LabelTaken) => AccountOutcome::LabelTaken,
        Err(E::Rejected { reason }) => AccountOutcome::Rejected { reason },
        Err(E::ProviderUnavailable { reason }) => AccountOutcome::Unavailable { reason },
        Err(E::NotFound) => AccountOutcome::NotFound,
        Err(E::ActiveAccountInUse) => AccountOutcome::ActiveAccountInUse,
        Err(E::SingleAccount) => AccountOutcome::SingleAccount,
        Err(E::BaseUrl) => AccountOutcome::BaseUrl,
        Err(E::ModelEmpty) => AccountOutcome::ModelEmpty,
        Err(E::ModelMissing { model, available }) => {
            AccountOutcome::ModelMissing { model, available }
        }
        Err(E::NoJsonSchema { reason }) => AccountOutcome::NoJsonSchema { reason },
        Err(E::LanguageModelInUse) => AccountOutcome::LanguageModelInUse,
        Err(E::Studio(error)) => return Err(internal(error)),
    })
}

/// The accounts of every provider on the API Keys tab:
/// `POST /api/provider-accounts`.
#[server(endpoint = "provider-accounts")]
pub async fn list_provider_accounts() -> Result<Vec<ProviderAccountsView>, ServerFnError> {
    let lists = studio()?.all_provider_accounts().await.map_err(internal)?;
    Ok(lists
        .into_iter()
        .map(|list| ProviderAccountsView {
            provider: list.provider.into(),
            accounts: list.accounts.into_iter().map(account_view).collect(),
        })
        .collect())
}

/// One provider's accounts: `POST /api/provider-accounts/provider`.
#[server(endpoint = "provider-accounts/provider")]
pub async fn provider_accounts(
    provider: KeyProvider,
) -> Result<ProviderAccountsView, ServerFnError> {
    accounts_of(provider).await
}

/// Tests the key and adds account `label` (with its region, for Azure
/// Speech): `POST /api/provider-accounts/add`.
#[server(endpoint = "provider-accounts/add")]
pub async fn add_provider_account(
    provider: KeyProvider,
    label: String,
    key: String,
    #[server(default)] region: Option<String>,
) -> Result<AccountOutcome, ServerFnError> {
    let region = region.filter(|region| !region.trim().is_empty());
    let result = studio()?
        .add_provider_account(provider.into(), &label, &key, region.as_deref())
        .await;
    outcome(provider, result).await
}

/// Makes account `id` the provider's active one:
/// `POST /api/provider-accounts/activate`.
#[server(endpoint = "provider-accounts/activate")]
pub async fn activate_provider_account(
    provider: KeyProvider,
    id: i64,
) -> Result<AccountOutcome, ServerFnError> {
    let result = studio()?.activate_provider_account(id.into()).await;
    outcome(provider, result).await
}

/// Renames account `id` and, when a key is given, tests it and replaces
/// the account's key: `POST /api/provider-accounts/edit`.
#[server(endpoint = "provider-accounts/edit")]
pub async fn edit_provider_account(
    provider: KeyProvider,
    id: i64,
    label: String,
    #[server(default)] key: String,
    #[server(default)] region: Option<String>,
) -> Result<AccountOutcome, ServerFnError> {
    let studio = studio()?;
    let id = studio::ProviderAccountId::from(id);
    let renamed = studio.rename_provider_account(id, &label).await;
    if renamed.is_err() || key.trim().is_empty() {
        return outcome(provider, renamed).await;
    }
    let region = region.filter(|region| !region.trim().is_empty());
    let result = studio
        .replace_provider_account_key(id, &key, region.as_deref())
        .await;
    outcome(provider, result).await
}

/// Tests the endpoint and adds LLM Custom account `label`:
/// `POST /api/provider-accounts/custom-llm/add`.
#[server(endpoint = "provider-accounts/custom-llm/add")]
pub async fn add_custom_llm_account(
    label: String,
    base_url: String,
    model: String,
    #[server(default)] key: String,
) -> Result<AccountOutcome, ServerFnError> {
    let result = studio()?
        .add_custom_llm_account(studio::CustomLlmFields {
            label: &label,
            base_url: &base_url,
            model: &model,
            api_key: Some(&key),
        })
        .await;
    outcome(KeyProvider::CustomLlm, result).await
}

/// Renames LLM Custom account `id` and sets its endpoint; a new base URL,
/// model or key (an empty key keeps the saved one) is tested first:
/// `POST /api/provider-accounts/custom-llm/edit`.
#[server(endpoint = "provider-accounts/custom-llm/edit")]
pub async fn edit_custom_llm_account(
    id: i64,
    label: String,
    base_url: String,
    model: String,
    #[server(default)] key: String,
) -> Result<AccountOutcome, ServerFnError> {
    let result = studio()?
        .edit_custom_llm_account(
            id.into(),
            studio::CustomLlmFields {
                label: &label,
                base_url: &base_url,
                model: &model,
                api_key: Some(&key),
            },
        )
        .await;
    outcome(KeyProvider::CustomLlm, result).await
}

/// Deletes account `id`: `POST /api/provider-accounts/delete`.
#[server(endpoint = "provider-accounts/delete")]
pub async fn delete_provider_account(
    provider: KeyProvider,
    id: i64,
) -> Result<AccountOutcome, ServerFnError> {
    let result = studio()?.delete_provider_account(id.into()).await;
    outcome(provider, result).await
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::KeyProvider;

    #[test]
    fn provider_names_are_studios() {
        for provider in studio::Provider::ALL.into_iter().chain([
            studio::Provider::Telegram,
            studio::Provider::ClaudeSubscription,
            studio::Provider::CustomLlm,
        ]) {
            assert_eq!(KeyProvider::from(provider).name(), provider.name());
        }
    }

    #[test]
    fn the_setup_wizard_does_not_wait_for_a_runware_key() {
        assert!(!KeyProvider::Runware.required());
    }
}
