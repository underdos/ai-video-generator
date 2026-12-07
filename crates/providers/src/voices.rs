//! Voices the Narrator and Characters can speak with (spec #1, US 13;
//! spec #41, US 11–14), from every voice provider.
//!
//! A voice is stored with its provider, as a [`VoiceId`]:
//! `elevenlabs:<voice id>`, `azure:<voice name>`, or `operator` (the
//! Operator's own recorded voice).
//!
//! [`HttpVoiceCatalog`] lists the voices in the Operator's ElevenLabs
//! account (premade voices included) that speak a language;
//! [`AzureVoiceCatalog`] lists Azure Speech's standard neural voices for it.
//! [`StandInVoiceCatalog`] answers as scripted, for tests and Dry Runs.
//! Listing voices costs nothing.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;

use crate::keys::{BoxFuture, Credentials, Provider, azure_host, reason, redact};

/// Who speaks a voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VoiceProvider {
    /// ElevenLabs text to speech, the default.
    ElevenLabs,
    /// Azure Speech text to speech (free tier F0).
    Azure,
    /// The Operator's own recorded voice.
    Operator,
}

impl VoiceProvider {
    /// The providers whose voices are synthesised, in the order pickers
    /// list them.
    pub const SYNTHESISED: [VoiceProvider; 2] = [VoiceProvider::ElevenLabs, VoiceProvider::Azure];

    /// The prefix of its voice ids.
    pub fn slug(self) -> &'static str {
        match self {
            VoiceProvider::ElevenLabs => "elevenlabs",
            VoiceProvider::Azure => "azure",
            VoiceProvider::Operator => "operator",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        [Self::ElevenLabs, Self::Azure, Self::Operator]
            .into_iter()
            .find(|provider| provider.slug() == slug)
    }

    /// What synthesising 1,000 characters with its voices costs: nothing
    /// on Azure's free tier, nothing for the Operator's own recorded voice.
    pub fn price_per_1000_characters(self) -> crate::Cost {
        match self {
            VoiceProvider::ElevenLabs => crate::speech::ElevenLabsSpeech::PRICE_PER_1000_CHARACTERS,
            VoiceProvider::Azure | VoiceProvider::Operator => crate::Cost::ZERO,
        }
    }

    /// Whose API key its voices need; `None` for the Operator's own voice.
    pub fn key_provider(self) -> Option<Provider> {
        match self {
            VoiceProvider::ElevenLabs => Some(Provider::ElevenLabs),
            VoiceProvider::Azure => Some(Provider::AzureSpeech),
            VoiceProvider::Operator => None,
        }
    }
}

/// A voice together with its provider: `elevenlabs:<id>`, `azure:<name>`,
/// or `operator`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VoiceId {
    provider: VoiceProvider,
    name: String,
}

impl VoiceId {
    /// The voice id that is reserved for the Operator's own voice.
    pub const OPERATOR: &'static str = "operator";

    pub fn elevenlabs(id: impl Into<String>) -> Self {
        Self {
            provider: VoiceProvider::ElevenLabs,
            name: id.into(),
        }
    }

    pub fn azure(name: impl Into<String>) -> Self {
        Self {
            provider: VoiceProvider::Azure,
            name: name.into(),
        }
    }

    pub fn operator() -> Self {
        Self {
            provider: VoiceProvider::Operator,
            name: String::new(),
        }
    }

    /// Reads a stored voice id. An id without a known provider prefix is
    /// an ElevenLabs voice id, as every id was before providers were
    /// stored with voices. `None` for an empty id or an empty voice name.
    pub fn parse(id: &str) -> Option<Self> {
        let id = id.trim();
        if id == Self::OPERATOR {
            return Some(Self::operator());
        }
        let (provider, name) = match id.split_once(':') {
            Some((prefix, name)) => match VoiceProvider::from_slug(prefix) {
                Some(VoiceProvider::Operator) => return None,
                Some(provider) => (provider, name.trim()),
                None => (VoiceProvider::ElevenLabs, id),
            },
            None => (VoiceProvider::ElevenLabs, id),
        };
        (!name.is_empty()).then(|| Self {
            provider,
            name: name.to_owned(),
        })
    }

    pub fn provider(&self) -> VoiceProvider {
        self.provider
    }

    /// The provider's own id for the voice (an ElevenLabs voice id, an
    /// Azure voice name); empty for the Operator's voice.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl std::fmt::Display for VoiceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.provider {
            VoiceProvider::Operator => f.write_str(Self::OPERATOR),
            provider => write!(f, "{}:{}", provider.slug(), self.name),
        }
    }
}

/// A voice the Operator can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    /// The voice with its provider, as stored ([`VoiceId`]).
    pub id: String,
    pub name: String,
    /// The voice's own description, else its labels (e.g. `deep, middle
    /// aged, male`). May be empty.
    pub description: String,
    /// A short sample, in the asked language when ElevenLabs has one.
    pub preview_url: Option<String>,
}

impl Voice {
    /// Who speaks it.
    pub fn provider(&self) -> Option<VoiceProvider> {
        VoiceId::parse(&self.id).map(|id| id.provider())
    }
}

/// Why voices could not be listed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VoiceListError {
    /// The provider refused the request (bad key, missing permission).
    /// Asking again will not help.
    #[error("the voice provider refused the request: {reason}")]
    Rejected { reason: String },
    /// The provider could not be asked (network error, rate limit, outage).
    #[error("the voice provider is unavailable: {reason}")]
    Unavailable { reason: String },
}

impl VoiceListError {
    /// Asking again later may succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(self, VoiceListError::Unavailable { .. })
    }
}

/// Lists one provider's voices that speak a language.
pub trait VoiceCatalog: Send + Sync + 'static {
    /// Voices for `language` (ISO 639-1, e.g. `id`), using the provider's
    /// `credentials`.
    fn voices<'a>(
        &'a self,
        credentials: &'a Credentials,
        language: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Voice>, VoiceListError>>;
}

/// The real ElevenLabs adapter.
#[derive(Debug, Clone)]
pub struct HttpVoiceCatalog {
    client: reqwest::Client,
    base_url: String,
}

const TIMEOUT: Duration = Duration::from_secs(15);
/// The most voices ElevenLabs returns per page.
const PAGE_SIZE: &str = "100";
/// A bound on paging, in case ElevenLabs keeps saying there is more.
const MAX_PAGES: usize = 10;

impl HttpVoiceCatalog {
    /// `base_url` is the ElevenLabs API, e.g. `https://api.elevenlabs.io`.
    pub fn new(base_url: &str) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
        }
    }

    async fn list(&self, key: &str, language: &str) -> Result<Vec<Voice>, VoiceListError> {
        let mut voices = Vec::new();
        let mut page_token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut request = self
                .client
                .get(format!("{}/v2/voices", self.base_url))
                .header("xi-api-key", key)
                .query(&[("page_size", PAGE_SIZE), ("include_total_count", "false")]);
            if let Some(token) = &page_token {
                request = request.query(&[("next_page_token", token)]);
            }
            let page = fetch_page(request, key).await?;
            voices.extend(
                page.voices
                    .into_iter()
                    .filter_map(|voice| voice.for_language(language)),
            );
            match page.next_page_token {
                Some(token) if page.has_more => page_token = Some(token),
                _ => break,
            }
        }
        Ok(voices)
    }
}

impl VoiceCatalog for HttpVoiceCatalog {
    fn voices<'a>(
        &'a self,
        credentials: &'a Credentials,
        language: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Voice>, VoiceListError>> {
        Box::pin(self.list(&credentials.key, language))
    }
}

async fn fetch_page(request: reqwest::RequestBuilder, key: &str) -> Result<Page, VoiceListError> {
    let body = fetch(request, key, "ElevenLabs").await?;
    serde_json::from_str(&body).map_err(|_| VoiceListError::Unavailable {
        reason: "ElevenLabs answered with an unexpected voice list".into(),
    })
}

/// The body of a successful answer from `provider`, else why there is none.
async fn fetch(
    request: reqwest::RequestBuilder,
    key: &str,
    provider: &str,
) -> Result<String, VoiceListError> {
    let response = request.send().await.map_err(|error| {
        let reason = if error.is_timeout() {
            format!("{provider} did not answer in time")
        } else if error.is_connect() {
            format!("could not connect to {provider}")
        } else {
            format!("the request to {provider} failed")
        };
        VoiceListError::Unavailable { reason }
    })?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if status.is_success() {
        return Ok(body);
    }
    let json = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
    let reason = redact(&reason(status, &json), key);
    if crate::transient(status) {
        Err(VoiceListError::Unavailable { reason })
    } else {
        Err(VoiceListError::Rejected { reason })
    }
}

/// One page of `GET /v2/voices`; only the fields used here.
#[derive(Debug, Deserialize)]
struct Page {
    voices: Vec<VoiceRecord>,
    #[serde(default)]
    has_more: bool,
    next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct VoiceRecord {
    voice_id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    preview_url: Option<String>,
    #[serde(default)]
    labels: HashMap<String, String>,
    #[serde(default)]
    verified_languages: Option<Vec<VerifiedLanguage>>,
}

#[derive(Debug, Deserialize)]
struct VerifiedLanguage {
    language: String,
    #[serde(default)]
    preview_url: Option<String>,
}

impl VoiceRecord {
    /// The voice, if it is verified or labelled for `language`.
    fn for_language(self, language: &str) -> Option<Voice> {
        let matches = |code: &str| {
            let code = code.to_lowercase();
            code == language || code.starts_with(&format!("{language}-"))
        };
        let verified = self
            .verified_languages
            .iter()
            .flatten()
            .find(|verified| matches(&verified.language));
        let labelled = self
            .labels
            .get("language")
            .is_some_and(|code| matches(code));
        if verified.is_none() && !labelled {
            return None;
        }
        let preview_url = verified
            .and_then(|verified| verified.preview_url.clone())
            .or_else(|| self.preview_url.clone());
        let description = match self.description.as_deref().map(str::trim) {
            Some(description) if !description.is_empty() => description.to_owned(),
            _ => ["descriptive", "age", "gender"]
                .iter()
                .filter_map(|label| self.labels.get(*label))
                .map(|value| value.replace('_', " "))
                .collect::<Vec<_>>()
                .join(", "),
        };
        Some(Voice {
            name: self.name.unwrap_or_else(|| self.voice_id.clone()),
            id: VoiceId::elevenlabs(self.voice_id).to_string(),
            description,
            preview_url,
        })
    }
}

/// Where a region's Azure voice list is, below its text-to-speech host.
pub const AZURE_VOICE_LIST_PATH: &str = "/cognitiveservices/voices/list";

/// The real Azure Speech adapter: the region's voice list
/// (`GET /cognitiveservices/voices/list`), keeping the standard neural
/// voices of the language's locale (`id-ID`, `en-US`). HD and MAI voices
/// (names with a `:`) are left out: nothing shows the free tier can use
/// them. Azure has no preview samples, so `preview_url` is `None`.
#[derive(Debug, Clone)]
pub struct AzureVoiceCatalog {
    client: reqwest::Client,
    /// The text-to-speech host, with `{region}` where the region goes.
    host: String,
}

impl AzureVoiceCatalog {
    /// `host` is Azure's regional text-to-speech host with a `{region}`
    /// placeholder, e.g. `https://{region}.tts.speech.microsoft.com`.
    pub fn new(host: &str) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            host: host.to_owned(),
        }
    }

    async fn list(
        &self,
        credentials: &Credentials,
        language: &str,
    ) -> Result<Vec<Voice>, VoiceListError> {
        let region = credentials
            .region
            .as_deref()
            .filter(|region| crate::keys::valid_region(region))
            .ok_or_else(|| VoiceListError::Rejected {
                reason: "no valid Azure region is saved with the key".into(),
            })?;
        let Some(locale) = azure_locale(language) else {
            return Ok(Vec::new());
        };
        let request = self
            .client
            .get(format!(
                "{}{AZURE_VOICE_LIST_PATH}",
                azure_host(&self.host, region)
            ))
            .header("Ocp-Apim-Subscription-Key", &credentials.key);
        let body = fetch(request, &credentials.key, "Azure Speech").await?;
        let voices: Vec<AzureVoiceRecord> =
            serde_json::from_str(&body).map_err(|_| VoiceListError::Unavailable {
                reason: "Azure Speech answered with an unexpected voice list".into(),
            })?;
        Ok(voices
            .into_iter()
            .filter(|voice| {
                voice.locale == locale
                    && voice.voice_type == "Neural"
                    && !voice.short_name.contains(':')
            })
            .map(AzureVoiceRecord::into_voice)
            .collect())
    }
}

impl VoiceCatalog for AzureVoiceCatalog {
    fn voices<'a>(
        &'a self,
        credentials: &'a Credentials,
        language: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Voice>, VoiceListError>> {
        Box::pin(self.list(credentials, language))
    }
}

/// The Azure locale whose voices speak `language` (ISO 639-1).
pub fn azure_locale(language: &str) -> Option<&'static str> {
    match language {
        "id" => Some("id-ID"),
        "en" => Some("en-US"),
        _ => None,
    }
}

/// One entry of Azure's voice list; only the fields used here.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AzureVoiceRecord {
    short_name: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    gender: Option<String>,
    #[serde(default)]
    locale: String,
    #[serde(default)]
    voice_type: String,
}

impl AzureVoiceRecord {
    fn into_voice(self) -> Voice {
        let gender = match self.gender.as_deref() {
            Some("Female") => Some("perempuan"),
            Some("Male") => Some("laki-laki"),
            _ => None,
        };
        let description = match gender {
            Some(gender) => format!("{} · {gender}", self.locale),
            None => self.locale.clone(),
        };
        Voice {
            name: self
                .display_name
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| self.short_name.clone()),
            id: VoiceId::azure(self.short_name).to_string(),
            description,
            preview_url: None,
        }
    }
}

/// A scriptable catalog: no voices for any language unless told otherwise.
/// Clones share their script.
#[derive(Debug, Clone, Default)]
pub struct StandInVoiceCatalog {
    state: Arc<Mutex<StandInState>>,
}

#[derive(Debug, Default)]
struct StandInState {
    voices: HashMap<String, Vec<Voice>>,
    failure: Option<VoiceListError>,
    /// The key of every listing, in order.
    keys_used: Vec<String>,
}

impl StandInVoiceCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// From now on, `language` has these voices.
    pub fn set_voices(&self, language: &str, voices: Vec<Voice>) {
        self.lock().voices.insert(language.to_owned(), voices);
    }

    /// From now on, every listing fails with `error` (`None` stops that).
    pub fn fail_with(&self, error: Option<VoiceListError>) {
        self.lock().failure = error;
    }

    /// The key each listing was asked with, oldest first.
    pub fn keys_used(&self) -> Vec<String> {
        self.lock().keys_used.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StandInState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl VoiceCatalog for StandInVoiceCatalog {
    fn voices<'a>(
        &'a self,
        credentials: &'a Credentials,
        language: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Voice>, VoiceListError>> {
        let answer = {
            let mut state = self.lock();
            state.keys_used.push(credentials.key.clone());
            match &state.failure {
                Some(error) => Err(error.clone()),
                None => Ok(state.voices.get(language).cloned().unwrap_or_default()),
            }
        };
        Box::pin(std::future::ready(answer))
    }
}
