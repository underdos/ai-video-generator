//! Voices the Narrator can speak with, from ElevenLabs (spec #1, US 13).
//!
//! [`HttpVoiceCatalog`] is the real adapter: it lists the voices in the
//! Operator's ElevenLabs account (premade voices included) and keeps those
//! that speak a language. [`StandInVoiceCatalog`] answers as scripted, for
//! tests and Dry Runs. Listing voices costs nothing.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;

use crate::keys::{BoxFuture, reason, redact};

/// A voice the Operator can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    /// ElevenLabs voice id.
    pub id: String,
    pub name: String,
    /// The voice's own description, else its labels (e.g. `deep, middle
    /// aged, male`). May be empty.
    pub description: String,
    /// A short sample, in the asked language when ElevenLabs has one.
    pub preview_url: Option<String>,
}

/// Why voices could not be listed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VoiceListError {
    /// ElevenLabs refused the request (bad key, missing permission).
    /// Asking again will not help.
    #[error("ElevenLabs refused the request: {reason}")]
    Rejected { reason: String },
    /// ElevenLabs could not be asked (network error, rate limit, outage).
    #[error("ElevenLabs is unavailable: {reason}")]
    Unavailable { reason: String },
}

impl VoiceListError {
    /// Asking again later may succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(self, VoiceListError::Unavailable { .. })
    }
}

/// Lists the voices that speak a language.
pub trait VoiceCatalog: Send + Sync + 'static {
    /// Voices for `language` (ISO 639-1, e.g. `id`), using the ElevenLabs
    /// API key `key`.
    fn voices<'a>(
        &'a self,
        key: &'a str,
        language: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Voice>, VoiceListError>>;
}

/// The real adapter, on the ElevenLabs API.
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
        key: &'a str,
        language: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Voice>, VoiceListError>> {
        Box::pin(self.list(key, language))
    }
}

async fn fetch_page(request: reqwest::RequestBuilder, key: &str) -> Result<Page, VoiceListError> {
    let response = request.send().await.map_err(|error| {
        let reason = if error.is_timeout() {
            "ElevenLabs did not answer in time"
        } else if error.is_connect() {
            "could not connect to ElevenLabs"
        } else {
            "the request to ElevenLabs failed"
        };
        VoiceListError::Unavailable {
            reason: reason.into(),
        }
    })?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if status.is_success() {
        return serde_json::from_str(&body).map_err(|_| VoiceListError::Unavailable {
            reason: "ElevenLabs answered with an unexpected voice list".into(),
        });
    }
    let json = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
    let reason = redact(&reason(status, &json), key);
    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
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
            id: self.voice_id,
            description,
            preview_url,
        })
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

    fn lock(&self) -> std::sync::MutexGuard<'_, StandInState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl VoiceCatalog for StandInVoiceCatalog {
    fn voices<'a>(
        &'a self,
        _key: &'a str,
        language: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Voice>, VoiceListError>> {
        let answer = {
            let state = self.lock();
            match &state.failure {
                Some(error) => Err(error.clone()),
                None => Ok(state.voices.get(language).cloned().unwrap_or_default()),
            }
        };
        Box::pin(std::future::ready(answer))
    }
}
