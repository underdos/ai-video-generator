//! Provider API keys: which providers hold one, and checking a key against
//! its provider before it is saved (spec #1, US 3–4; ADR-0005).
//!
//! [`HttpKeyValidator`] is the real adapter: one cheap, read-only request
//! per provider. [`StandInKeyValidator`] answers as scripted, for tests and
//! Dry Runs.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::Value;

use crate::openai_compat::{self, Endpoint, EndpointCheck, VisionCheck};

/// A boxed `Send` future, so validators can sit behind `dyn`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A provider whose API key the Operator enters in the UI. Keys are global,
/// not per Niche (ADR-0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Provider {
    /// Claude: research, Story, Publish Kit, Quality Check.
    Anthropic,
    /// fal.ai: image and video generation.
    Fal,
    /// Google Gemini API: image (Nano Banana 2) and video generation.
    Google,
    /// Runware: image and video generation from a prepaid balance.
    Runware,
    /// ElevenLabs: speech, music, sound effects.
    ElevenLabs,
    /// YouTube Data API: trend signals.
    YouTube,
    /// Azure Speech (free tier F0): voices. Its key works only in the
    /// region of the Operator's Speech resource, saved next to it.
    AzureSpeech,
    /// Telegram bot token: notifications and gate actions. Entered on its
    /// own settings tab, so it is not in [`Provider::ALL`].
    Telegram,
    /// Claude through the Operator's subscription and the Claude Code CLI
    /// (ADR-0007). Its secret is the `claude setup-token` token, entered
    /// in Settings → Claude, so it is not in [`Provider::ALL`]. Its calls
    /// are charged $0.
    ClaudeSubscription,
    /// LLM Custom: the Operator's own OpenAI-compatible language model
    /// servers (spec #64). Each account keeps a base URL and a model next
    /// to an optional key, so it is not in [`Provider::ALL`]; it is tested
    /// with [`KeyValidator::check_endpoint`].
    CustomLlm,
}

impl Provider {
    /// Every provider on the API Keys tab, in the order the UI lists them
    /// (the Telegram bot has a tab of its own, and spends nothing).
    pub const ALL: [Provider; 7] = [
        Provider::Anthropic,
        Provider::Fal,
        Provider::Google,
        Provider::Runware,
        Provider::ElevenLabs,
        Provider::AzureSpeech,
        Provider::YouTube,
    ];

    /// Stable identifier, used in the database and between UI and server.
    pub fn slug(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::Fal => "fal",
            Provider::Google => "google",
            Provider::Runware => "runware",
            Provider::ElevenLabs => "elevenlabs",
            Provider::YouTube => "youtube",
            Provider::AzureSpeech => "azure",
            Provider::Telegram => "telegram",
            Provider::ClaudeSubscription => "claude_subscription",
            Provider::CustomLlm => "custom_llm",
        }
    }

    /// Its name in messages to the Operator ("fal.ai: saldo akun ... habis").
    pub const fn name(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic",
            Provider::Fal => "fal.ai",
            Provider::Google => "Google Gemini",
            Provider::Runware => "Runware",
            Provider::ElevenLabs => "ElevenLabs",
            Provider::YouTube => "YouTube",
            Provider::AzureSpeech => "Azure Speech",
            Provider::Telegram => "Telegram",
            Provider::ClaudeSubscription => "Claude",
            Provider::CustomLlm => "LLM Custom",
        }
    }

    /// Whether the provider's key works only in a region, which is saved
    /// with it (see [`Credentials`]).
    pub fn needs_region(self) -> bool {
        self == Provider::AzureSpeech
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .chain([
                Provider::Telegram,
                Provider::ClaudeSubscription,
                Provider::CustomLlm,
            ])
            .find(|provider| provider.slug() == slug)
    }
}

/// A saved Provider Account's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProviderAccountId(i64);

impl ProviderAccountId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for ProviderAccountId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// The Provider Account every call to a provider uses: one named, saved
/// set of credentials, the provider's active one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveAccount {
    pub id: ProviderAccountId,
    /// The Operator's name for it, e.g. `Utama` or `Kantor`.
    pub label: String,
}

/// A provider's key as one call reads it: the active account's key and
/// which account that is, read together. The call tags its errors with the
/// account ([`AccountKey::tag`]), so a usage limit or "Kredit habis" lands
/// on the account that made the call even when the Operator activated
/// another one meanwhile. Never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountKey {
    pub key: String,
    /// `None` when the store keeps no accounts (stand-ins, tests).
    pub account: Option<ProviderAccountId>,
}

impl AccountKey {
    /// `error`, marked as made with this key's account.
    pub fn tag(&self, error: crate::ProviderError) -> crate::ProviderError {
        error.on_account(self.account)
    }
}

impl std::fmt::Debug for AccountKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountKey")
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

/// What a provider said about a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyCheck {
    /// The provider accepted the key. `quota_used_percent` is how much of
    /// the current quota period is used, when the provider reports it.
    Valid { quota_used_percent: Option<u8> },
    /// The provider refused the key, for `reason` (status and message).
    Rejected { reason: String },
    /// The provider could not be asked (network error, rate limit, outage),
    /// so the key is neither good nor bad yet.
    Unavailable { reason: String },
}

/// A key and, for a provider that [needs one](Provider::needs_region), the
/// region it works in. Never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub key: String,
    /// E.g. `southeastasia` for Azure Speech; `None` for other providers.
    pub region: Option<String>,
}

impl Credentials {
    /// A key that works everywhere.
    pub fn key(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            region: None,
        }
    }

    /// A key that works in `region`.
    pub fn in_region(key: impl Into<String>, region: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            region: Some(region.into()),
        }
    }
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

/// Whether `region` looks like an Azure region name (`southeastasia`,
/// `westeurope`): lowercase letters and digits only. It becomes part of a
/// host name, so nothing else is let through.
pub fn valid_region(region: &str) -> bool {
    !region.is_empty()
        && region.len() <= 40
        && region
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// Checks a key against its provider.
pub trait KeyValidator: Send + Sync + 'static {
    fn check<'a>(&'a self, provider: Provider, key: &'a str) -> BoxFuture<'a, KeyCheck>;

    /// Checks a key with its region, for a provider that
    /// [needs one](Provider::needs_region). Others ignore the region.
    fn check_credentials<'a>(
        &'a self,
        provider: Provider,
        credentials: &'a Credentials,
    ) -> BoxFuture<'a, KeyCheck> {
        self.check(provider, &credentials.key)
    }

    /// Tests an LLM Custom endpoint: its models list and one chat with a
    /// JSON schema ([`openai_compat::Client::check`]).
    fn check_endpoint<'a>(&'a self, endpoint: &'a Endpoint) -> BoxFuture<'a, EndpointCheck> {
        let _ = endpoint;
        Box::pin(std::future::ready(EndpointCheck::Unreachable {
            reason: "this validator cannot check LLM Custom endpoints".into(),
        }))
    }

    /// Tests whether an LLM Custom endpoint's model reads images, before
    /// Quality Check moves to it ([`openai_compat::Client::check_vision`]).
    fn check_vision<'a>(&'a self, endpoint: &'a Endpoint) -> BoxFuture<'a, VisionCheck> {
        let _ = endpoint;
        Box::pin(std::future::ready(VisionCheck::Failed {
            reason: "this validator cannot test LLM Custom endpoints with an image".into(),
        }))
    }
}

/// Base URLs of the providers' APIs (no trailing slash).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderEndpoints {
    pub anthropic: String,
    /// fal.ai platform API (pricing, key checks).
    pub fal: String,
    /// fal.ai queue, where image and video jobs run.
    pub fal_queue: String,
    /// The Gemini API (`generativelanguage.googleapis.com`).
    pub google: String,
    /// Runware's REST API, where every task is posted.
    pub runware: String,
    pub elevenlabs: String,
    pub youtube: String,
    /// The Telegram Bot API.
    pub telegram: String,
    /// Azure Speech's regional text-to-speech host, with `{region}` where
    /// the region goes (see [`ProviderEndpoints::azure_speech_in`]).
    pub azure_speech: String,
}

impl ProviderEndpoints {
    /// The real providers.
    pub fn production() -> Self {
        Self {
            anthropic: "https://api.anthropic.com".into(),
            fal: "https://api.fal.ai".into(),
            fal_queue: "https://queue.fal.run".into(),
            google: "https://generativelanguage.googleapis.com".into(),
            runware: "https://api.runware.ai/v1".into(),
            elevenlabs: "https://api.elevenlabs.io".into(),
            youtube: "https://www.googleapis.com".into(),
            telegram: "https://api.telegram.org".into(),
            azure_speech: "https://{region}.tts.speech.microsoft.com".into(),
        }
    }

    /// The Azure Speech host of `region`.
    pub fn azure_speech_in(&self, region: &str) -> String {
        azure_host(&self.azure_speech, region)
    }

    /// Every provider at one base URL, e.g. a local mock server.
    pub fn all_at(base: &str) -> Self {
        let base = base.trim_end_matches('/').to_owned();
        Self {
            anthropic: base.clone(),
            fal: base.clone(),
            fal_queue: base.clone(),
            google: base.clone(),
            runware: base.clone(),
            elevenlabs: base.clone(),
            youtube: base.clone(),
            telegram: base.clone(),
            azure_speech: base,
        }
    }
}

/// `template` with `{region}` replaced, without a trailing slash.
pub(crate) fn azure_host(template: &str, region: &str) -> String {
    template
        .replace("{region}", region)
        .trim_end_matches('/')
        .to_owned()
}

impl Default for ProviderEndpoints {
    fn default() -> Self {
        Self::production()
    }
}

/// The real adapter: asks each provider's API whether it accepts the key.
#[derive(Debug, Clone)]
pub struct HttpKeyValidator {
    client: reqwest::Client,
    endpoints: ProviderEndpoints,
    /// For LLM Custom endpoints, whose calls may take
    /// [`openai_compat::CHECK_TIMEOUT`] each.
    llm: openai_compat::Client,
}

/// How long one key check may take before the provider counts as unavailable.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The fal.ai model whose price is asked for, only to make an
/// authenticated request that spends nothing.
const FAL_PROBE_ENDPOINT: &str = "fal-ai/flux/dev";

impl HttpKeyValidator {
    pub fn new(endpoints: ProviderEndpoints) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            endpoints,
            llm: openai_compat::Client::default(),
        }
    }

    /// How long one key check may take before the provider counts as
    /// unavailable (15 s unless set; each LLM Custom call 60 s unless set).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        self.llm = openai_compat::Client::new(timeout);
        self
    }

    async fn check_now(&self, provider: Provider, key: &str, region: Option<&str>) -> KeyCheck {
        let request = match provider {
            // Checked by running the Claude Code CLI with it, not over HTTP
            // (`claude::ClaudeCli::check_token`).
            Provider::ClaudeSubscription => {
                return KeyCheck::Unavailable {
                    reason: "the subscription token is checked with the Claude Code CLI".into(),
                };
            }
            // Checked with its base URL and model (`check_endpoint`).
            Provider::CustomLlm => {
                return KeyCheck::Unavailable {
                    reason: "an LLM Custom account is checked with its endpoint".into(),
                };
            }
            // Listing models is free and needs a valid key.
            Provider::Anthropic => self
                .client
                .get(format!("{}/v1/models", self.endpoints.anthropic))
                .query(&[("limit", "1")])
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01"),
            // Pricing needs an authenticated caller and spends nothing.
            Provider::Fal => self
                .client
                .get(format!("{}/v1/models/pricing", self.endpoints.fal))
                .query(&[("endpoint_id", FAL_PROBE_ENDPOINT)])
                .header(reqwest::header::AUTHORIZATION, format!("Key {key}")),
            // Listing models is free and needs a valid key; the header keeps
            // the key out of the URL.
            Provider::Google => self
                .client
                .get(format!("{}/v1beta/models", self.endpoints.google))
                .query(&[("pageSize", "1")])
                .header("x-goog-api-key", key),
            // The account's details: a free task that needs a valid key
            // (`docs/research/rewind-runware.md` §2.7).
            Provider::Runware => self
                .client
                .post(&self.endpoints.runware)
                .bearer_auth(key)
                .json(&serde_json::json!([{
                    "taskType": "accountManagement",
                    "taskUUID": uuid::Uuid::new_v4().to_string(),
                    "operation": "getDetails",
                }])),
            // The subscription also tells how much of the quota is used.
            Provider::ElevenLabs => self
                .client
                .get(format!(
                    "{}/v1/user/subscription",
                    self.endpoints.elevenlabs
                ))
                .header("xi-api-key", key),
            // One quota unit: the first entry of the most-popular chart.
            Provider::YouTube => self
                .client
                .get(format!("{}/youtube/v3/videos", self.endpoints.youtube))
                .query(&[
                    ("part", "id"),
                    ("chart", "mostPopular"),
                    ("maxResults", "1"),
                    ("key", key),
                ]),
            // Who the bot is: free, and needs a valid token.
            Provider::Telegram => self
                .client
                .get(format!("{}/bot{key}/getMe", self.endpoints.telegram)),
            // The region's voice list: free, and needs a key of that region.
            Provider::AzureSpeech => {
                let Some(region) = region.filter(|region| valid_region(region)) else {
                    return KeyCheck::Rejected {
                        reason: "no valid Azure region was given".into(),
                    };
                };
                self.client
                    .get(format!(
                        "{}{}",
                        self.endpoints.azure_speech_in(region),
                        crate::voices::AZURE_VOICE_LIST_PATH
                    ))
                    .header("Ocp-Apim-Subscription-Key", key)
            }
        };

        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => return request_failed(&error),
        };
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

        if status.is_success() {
            let quota_used_percent = match provider {
                Provider::ElevenLabs => elevenlabs_quota_used(&body),
                _ => None,
            };
            return KeyCheck::Valid { quota_used_percent };
        }
        if provider == Provider::YouTube && youtube_quota_exhausted(status, &body) {
            // The key works; today's quota is simply used up.
            return KeyCheck::Valid {
                quota_used_percent: Some(100),
            };
        }

        let reason = redact(&reason(status, &body), key);
        if crate::transient(status) {
            KeyCheck::Unavailable { reason }
        } else {
            KeyCheck::Rejected { reason }
        }
    }
}

impl KeyValidator for HttpKeyValidator {
    fn check<'a>(&'a self, provider: Provider, key: &'a str) -> BoxFuture<'a, KeyCheck> {
        Box::pin(self.check_now(provider, key, None))
    }

    fn check_credentials<'a>(
        &'a self,
        provider: Provider,
        credentials: &'a Credentials,
    ) -> BoxFuture<'a, KeyCheck> {
        Box::pin(self.check_now(provider, &credentials.key, credentials.region.as_deref()))
    }

    fn check_endpoint<'a>(&'a self, endpoint: &'a Endpoint) -> BoxFuture<'a, EndpointCheck> {
        Box::pin(self.llm.check(endpoint))
    }

    fn check_vision<'a>(&'a self, endpoint: &'a Endpoint) -> BoxFuture<'a, VisionCheck> {
        Box::pin(self.llm.check_vision(endpoint))
    }
}

/// A failed request, described without its URL (YouTube's and Telegram's
/// carry the key).
fn request_failed(error: &reqwest::Error) -> KeyCheck {
    if error.is_builder() {
        return KeyCheck::Rejected {
            reason: "the key contains characters that are not allowed".into(),
        };
    }
    let reason = if error.is_timeout() {
        "the provider did not answer in time"
    } else if error.is_connect() {
        "could not connect to the provider"
    } else {
        "the request to the provider failed"
    };
    KeyCheck::Unavailable {
        reason: reason.into(),
    }
}

/// `"401 Unauthorized: invalid x-api-key"`: the status and the provider's
/// own message, wherever its error format keeps it.
pub(crate) fn reason(status: StatusCode, body: &Value) -> String {
    let status_line = match status.canonical_reason() {
        Some(text) => format!("{} {text}", status.as_u16()),
        None => status.as_u16().to_string(),
    };
    let message = [
        "/error/message",
        "/errors/0/message",
        "/detail/message",
        "/detail",
        "/message",
        "/description",
        "/error",
    ]
    .into_iter()
    .find_map(|pointer| body.pointer(pointer).and_then(Value::as_str));
    match message {
        Some(message) if !message.trim().is_empty() => format!("{status_line}: {}", message.trim()),
        _ => status_line,
    }
}

/// Never repeat the key back, even when a provider echoes it.
pub(crate) fn redact(text: &str, key: &str) -> String {
    if key.is_empty() {
        text.to_owned()
    } else {
        text.replace(key, "••••")
    }
}

fn elevenlabs_quota_used(body: &Value) -> Option<u8> {
    let used = body.get("character_count")?.as_u64()?;
    let limit = body.get("character_limit")?.as_u64()?;
    if limit == 0 {
        return None;
    }
    u8::try_from((used.saturating_mul(100) / limit).min(100)).ok()
}

fn youtube_quota_exhausted(status: StatusCode, body: &Value) -> bool {
    status == StatusCode::FORBIDDEN
        && body
            .pointer("/error/errors")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|error| error.get("reason").and_then(Value::as_str))
            .any(|reason| matches!(reason, "quotaExceeded" | "dailyLimitExceeded"))
}

/// A scriptable validator: every key is valid unless told otherwise.
/// Clones share their script and their record of checks.
#[derive(Debug, Clone, Default)]
pub struct StandInKeyValidator {
    state: Arc<Mutex<StandInState>>,
}

#[derive(Debug, Default)]
struct StandInState {
    answers: HashMap<Provider, KeyCheck>,
    checks: Vec<Provider>,
    endpoint_answer: Option<EndpointCheck>,
    endpoints: Vec<Endpoint>,
    vision_answer: Option<VisionCheck>,
    visions: Vec<Endpoint>,
}

impl StandInKeyValidator {
    pub fn new() -> Self {
        Self::default()
    }

    /// From now on, every key for `provider` gets `answer`.
    pub fn answer(&self, provider: Provider, answer: KeyCheck) {
        self.lock().answers.insert(provider, answer);
    }

    /// The providers asked so far, in order.
    pub fn checks(&self) -> Vec<Provider> {
        self.lock().checks.clone()
    }

    /// From now on, every LLM Custom endpoint gets `answer` (until then,
    /// every endpoint is valid).
    pub fn answer_endpoint(&self, answer: EndpointCheck) {
        self.lock().endpoint_answer = Some(answer);
    }

    /// The LLM Custom endpoints checked so far, in order.
    pub fn endpoints_checked(&self) -> Vec<Endpoint> {
        self.lock().endpoints.clone()
    }

    /// From now on, every image test gets `answer` (until then, every
    /// endpoint reads images).
    pub fn answer_vision(&self, answer: VisionCheck) {
        self.lock().vision_answer = Some(answer);
    }

    /// The LLM Custom endpoints tested with an image so far, in order.
    pub fn visions_checked(&self) -> Vec<Endpoint> {
        self.lock().visions.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StandInState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl KeyValidator for StandInKeyValidator {
    fn check<'a>(&'a self, provider: Provider, _key: &'a str) -> BoxFuture<'a, KeyCheck> {
        let answer = {
            let mut state = self.lock();
            state.checks.push(provider);
            state
                .answers
                .get(&provider)
                .cloned()
                .unwrap_or(KeyCheck::Valid {
                    quota_used_percent: None,
                })
        };
        Box::pin(std::future::ready(answer))
    }

    fn check_endpoint<'a>(&'a self, endpoint: &'a Endpoint) -> BoxFuture<'a, EndpointCheck> {
        let answer = {
            let mut state = self.lock();
            state.checks.push(Provider::CustomLlm);
            state.endpoints.push(endpoint.clone());
            state
                .endpoint_answer
                .clone()
                .unwrap_or(EndpointCheck::Valid)
        };
        Box::pin(std::future::ready(answer))
    }

    fn check_vision<'a>(&'a self, endpoint: &'a Endpoint) -> BoxFuture<'a, VisionCheck> {
        let answer = {
            let mut state = self.lock();
            state.visions.push(endpoint.clone());
            state.vision_answer.clone().unwrap_or(VisionCheck::Valid)
        };
        Box::pin(std::future::ready(answer))
    }
}
