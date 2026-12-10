//! Provider traits, real adapters, and stand-ins.
//!
//! One trait per capability, in a module of its own ([`writer`], [`speech`],
//! [`image`], [`video`], [`music`], [`sound_effects`], [`research`],
//! [`quality`], [`alignment`]; the notifier is [`telegram`]). Each trait has a real HTTP adapter
//! and a scriptable stand-in ([`stand_in`]) used for Dry Runs and tests
//! (ADR-0001).
//!
//! Every call that can cost money returns a [`Billed`] value: what the
//! provider made, who made it, and what it cost as the adapter reports or
//! prices it. The pipeline records that cost in the spending ledger, so
//! prices live in the adapters, not in the pipeline.

pub mod alignment;
pub mod claude;
pub mod image;
pub mod keys;
pub mod language_models;
pub mod media_model;
pub mod music;
pub mod openai_compat;
pub mod quality;
pub mod research;
pub mod runware;
pub mod sound_effects;
pub mod speech;
pub mod stand_in;
pub mod telegram;
pub mod video;
pub mod voices;
pub mod writer;

mod cost;
mod fal;
mod google;
mod media;

use std::sync::Arc;

pub use cost::Cost;
pub use keys::{AccountKey, BoxFuture, Provider, ProviderAccountId};
pub use media::Media;

/// What a provider is asked to do. Recorded with every charge, so spending
/// can be broken down per capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// Writing with a language model: Story, Publish Kit, small tasks.
    Writing,
    /// Voicing Lines.
    Speech,
    /// Generating stills and Character References.
    Image,
    /// Generating Motion Clips.
    Video,
    /// Background Music.
    Music,
    /// Trend research: web search and trend signals.
    Research,
    /// Sound Effects.
    SoundEffects,
    /// Quality Checks of generated Scene visuals.
    Quality,
    /// Word timings for Recorded Lines' takes.
    Alignment,
    /// Claude's work on Coded Scenes (spec #75): writing a Scene's code,
    /// fixing it and its Quality Check. Charged apart from Writing and
    /// Quality so the Operator sees what the Coded Scenes cost.
    CodedScene,
}

impl Capability {
    pub const ALL: [Capability; 10] = [
        Capability::Writing,
        Capability::Speech,
        Capability::Image,
        Capability::Video,
        Capability::Music,
        Capability::Research,
        Capability::SoundEffects,
        Capability::Quality,
        Capability::Alignment,
        Capability::CodedScene,
    ];

    /// Stable identifier, used in the database.
    pub fn slug(self) -> &'static str {
        match self {
            Capability::Writing => "writing",
            Capability::Speech => "speech",
            Capability::Image => "image",
            Capability::Video => "video",
            Capability::Music => "music",
            Capability::Research => "research",
            Capability::SoundEffects => "sound_effects",
            Capability::Quality => "quality",
            Capability::Alignment => "alignment",
            Capability::CodedScene => "coded_scene",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.slug() == slug)
    }
}

/// A provider call that failed. Adapters classify it: a retryable error
/// (timeout, rate limit, outage) is worth trying again later; a fatal one
/// (bad key, refused request) is not.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ProviderError {
    pub retryable: bool,
    pub message: String,
    /// Set when the Operator's Claude subscription hit its usage limit:
    /// when the limit resets. The call is worth repeating then, and not
    /// before (ADR-0007).
    pub usage_limit_until: Option<time::OffsetDateTime>,
    /// Set when the provider refused because the active account is out of
    /// credit (spec #54, US 23): which provider. Always fatal; the
    /// Production stops as "Kredit habis" until the Operator tops up or
    /// activates another account.
    pub out_of_credit: Option<Provider>,
    /// The Provider Account whose credentials the failed call used, when
    /// the adapter knows it ([`KeyStore::account_key`]). A usage limit or
    /// an out-of-credit stop is recorded on this account, not on whichever
    /// is active when the error arrives.
    pub account: Option<keys::ProviderAccountId>,
    /// How long the provider asked to wait before the call is tried again
    /// (Runware's `Retry-After`), when it named a wait. Only set on a
    /// retryable error.
    pub retry_after: Option<std::time::Duration>,
}

impl ProviderError {
    pub fn retryable(message: impl Into<String>) -> Self {
        Self {
            retryable: true,
            message: message.into(),
            usage_limit_until: None,
            out_of_credit: None,
            account: None,
            retry_after: None,
        }
    }

    pub fn fatal(message: impl Into<String>) -> Self {
        Self {
            retryable: false,
            message: message.into(),
            usage_limit_until: None,
            out_of_credit: None,
            account: None,
            retry_after: None,
        }
    }

    /// The subscription's usage limit is reached until `resets_at`. It is
    /// retryable, so code that only tells transient from fatal errors
    /// passes it on; the pipeline pauses until `resets_at` instead of
    /// retrying sooner.
    pub fn usage_limit(message: impl Into<String>, resets_at: time::OffsetDateTime) -> Self {
        Self {
            retryable: true,
            message: message.into(),
            usage_limit_until: Some(resets_at),
            out_of_credit: None,
            account: None,
            retry_after: None,
        }
    }

    /// `provider` refused because the active account has no credit left:
    /// fatal, never retried.
    pub fn out_of_credit(provider: Provider, message: impl Into<String>) -> Self {
        Self {
            retryable: false,
            message: message.into(),
            usage_limit_until: None,
            out_of_credit: Some(provider),
            account: None,
            retry_after: None,
        }
    }

    /// The same error, worth trying again no sooner than `wait` from now.
    pub(crate) fn after(mut self, wait: Option<std::time::Duration>) -> Self {
        self.retry_after = wait;
        self
    }

    /// The same error, made with `account`'s credentials. An account
    /// already named stays.
    pub fn on_account(mut self, account: Option<keys::ProviderAccountId>) -> Self {
        if self.account.is_none() {
            self.account = account;
        }
        self
    }

    /// A provider's refusal with the HTTP `status`: retryable when the
    /// status is [`transient`], fatal otherwise.
    pub(crate) fn from_status(status: reqwest::StatusCode, message: impl Into<String>) -> Self {
        if transient(status) {
            Self::retryable(message)
        } else {
            Self::fatal(message)
        }
    }
}

/// A rate limit, timeout, or outage (any 5xx, e.g. Claude's 529
/// "overloaded"): worth asking again later.
pub(crate) fn transient(status: reqwest::StatusCode) -> bool {
    use reqwest::StatusCode;
    status == StatusCode::TOO_MANY_REQUESTS
        || status == StatusCode::REQUEST_TIMEOUT
        || status.is_server_error()
}

/// What a provider made, which provider made it, and what it cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Billed<T> {
    pub value: T,
    pub provider: Provider,
    pub cost: Cost,
    /// What the call would have cost at API prices, when it was paid for
    /// another way (the Claude subscription reports `total_cost_usd`).
    /// Information only: it is not spending.
    pub estimate: Option<Cost>,
    /// The tokens a language model used, when the call reports them and
    /// they are not already priced into `cost` (LLM Custom, billed at $0).
    pub tokens: Option<Tokens>,
}

/// Tokens one language model call used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    /// Tokens of the request (system and user messages).
    pub prompt: u32,
    /// Tokens of the answer.
    pub completion: u32,
}

impl<T> Billed<T> {
    /// `value`, made by `provider` for `cost`, with no separate estimate.
    pub fn new(value: T, provider: Provider, cost: Cost) -> Self {
        Self {
            value,
            provider,
            cost,
            estimate: None,
            tokens: None,
        }
    }

    /// The same bill, recording the `tokens` the call used.
    pub fn with_tokens(mut self, tokens: Tokens) -> Self {
        self.tokens = Some(tokens);
        self
    }

    /// The same bill for another value.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Billed<U> {
        Billed {
            value: f(self.value),
            provider: self.provider,
            cost: self.cost,
            estimate: self.estimate,
            tokens: self.tokens,
        }
    }
}

/// Where real adapters get the Operator's API keys (stored encrypted by
/// Studio, ADR-0005). Studio implements it; see `Studio::key_store`.
/// Every answer comes from the provider's active Provider Account, read at
/// the time of the call, so activating another account changes the next
/// call.
pub trait KeyStore: Send + Sync + 'static {
    /// The decrypted key for `provider`, or `None` when none is saved.
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>>;

    /// The decrypted key for `provider` with the id of the account it
    /// belongs to, read together: what a call that may hit a usage limit or
    /// run out of credit reads, so its errors can name the account it used
    /// ([`keys::AccountKey::tag`]). Stores that keep no accounts answer with
    /// [`KeyStore::api_key`] and no account.
    fn account_key(
        &self,
        provider: Provider,
    ) -> BoxFuture<'_, Result<Option<keys::AccountKey>, ProviderError>> {
        Box::pin(async move {
            Ok(self
                .api_key(provider)
                .await?
                .map(|key| keys::AccountKey { key, account: None }))
        })
    }

    /// The region saved with `provider`'s key, for a provider that
    /// [needs one](Provider::needs_region); `None` otherwise.
    fn region(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let _ = provider;
        Box::pin(std::future::ready(Ok(None)))
    }

    /// The id and label of `provider`'s active account, for error
    /// messages; `None` when the provider has no account (or the store
    /// keeps no accounts).
    fn active_account(
        &self,
        provider: Provider,
    ) -> BoxFuture<'_, Result<Option<keys::ActiveAccount>, ProviderError>> {
        let _ = provider;
        Box::pin(std::future::ready(Ok(None)))
    }

    /// Which way Claude is reached, as the Operator chose in Settings →
    /// Claude. Stores that keep no choice use the API key.
    fn claude_backend(&self) -> BoxFuture<'_, Result<claude::ClaudeBackend, ProviderError>> {
        Box::pin(async { Ok(claude::ClaudeBackend::ApiKey) })
    }

    /// Which language model does `task`, as the Operator chose in Settings
    /// → Claude & LLM (spec #64, US 14). Read when each step runs. Stores
    /// that keep no choice use Claude.
    fn language_model(
        &self,
        task: language_models::LanguageTask,
    ) -> BoxFuture<'_, Result<language_models::LanguageModel, ProviderError>> {
        let _ = task;
        Box::pin(std::future::ready(Ok(
            language_models::LanguageModel::Claude,
        )))
    }

    /// The active LLM Custom account: its endpoint, id and name, read
    /// together. `None` when none is saved (or the store keeps none).
    fn custom_llm(
        &self,
    ) -> BoxFuture<'_, Result<Option<openai_compat::CustomLlmAccount>, ProviderError>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}

/// One provider per capability: the set a Production runs with. Studio
/// holds a real set and a stand-in set for Dry Runs.
#[derive(Clone)]
pub struct Providers {
    pub writer: Arc<dyn writer::Writer>,
    /// ElevenLabs speech, the default voice provider.
    pub speech: Arc<dyn speech::Speech>,
    /// Azure Speech voices (`azure:<voice name>`).
    pub azure_speech: Arc<dyn speech::Speech>,
    pub images: Arc<dyn image::ImageGenerator>,
    pub video: Arc<dyn video::VideoGenerator>,
    pub quality: Arc<dyn quality::QualityChecker>,
    pub music: Arc<dyn music::MusicSource>,
    pub sound_effects: Arc<dyn sound_effects::SoundEffects>,
    /// Word timings for Recorded Lines' takes.
    pub aligner: Arc<dyn alignment::Aligner>,
    /// Where trend research looks, in order.
    pub trends: Vec<Arc<dyn research::TrendSource>>,
}

impl Providers {
    /// Stand-ins for every capability: free, instant, placeholder output.
    pub fn stand_ins() -> Self {
        Self {
            writer: Arc::new(stand_in::StandInWriter::new()),
            speech: Arc::new(stand_in::StandInSpeech::new()),
            azure_speech: Arc::new(stand_in::StandInSpeech::azure()),
            images: Arc::new(stand_in::StandInImages::new()),
            video: Arc::new(stand_in::StandInVideo::new()),
            quality: Arc::new(stand_in::StandInQuality::new()),
            music: Arc::new(stand_in::StandInMusic::new()),
            sound_effects: Arc::new(stand_in::StandInSoundEffects::new()),
            aligner: Arc::new(stand_in::StandInAligner::new()),
            trends: vec![
                Arc::new(stand_in::StandInTrends::web_search()),
                Arc::new(stand_in::StandInTrends::youtube()),
            ],
        }
    }

    /// Every capability refuses with a fatal error, and research has no
    /// trend source. The starting point for the real set until each
    /// capability's adapter is plugged in.
    pub fn unavailable() -> Self {
        let unavailable = Arc::new(stand_in::Unavailable);
        Self {
            writer: unavailable.clone(),
            speech: unavailable.clone(),
            azure_speech: unavailable.clone(),
            images: unavailable.clone(),
            video: unavailable.clone(),
            quality: unavailable.clone(),
            music: unavailable.clone(),
            sound_effects: unavailable.clone(),
            aligner: unavailable,
            trends: Vec::new(),
        }
    }
}

impl Providers {
    /// The speech adapter that speaks voices of `provider`; `None` for the
    /// Operator's own voice, which is recorded, not synthesised.
    pub fn speech_for(&self, provider: voices::VoiceProvider) -> Option<&Arc<dyn speech::Speech>> {
        match provider {
            voices::VoiceProvider::ElevenLabs => Some(&self.speech),
            voices::VoiceProvider::Azure => Some(&self.azure_speech),
            voices::VoiceProvider::Operator => None,
        }
    }
}

impl std::fmt::Debug for Providers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Providers { .. }")
    }
}
