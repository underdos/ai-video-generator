//! Background Music: generated (ElevenLabs Music) or picked from the
//! Operator's local mood-tagged library.
//!
//! [`ElevenLabsMusic`] is the real adapter; the stand-in lives in
//! [`crate::stand_in`]. Picking from the library is Studio's job, since the
//! library is a folder on the server, not a provider.

use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::Value;

use crate::keys::{reason, redact};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// Supplies a music bed.
pub trait MusicSource: Send + Sync + 'static {
    fn music<'a>(
        &'a self,
        request: &'a MusicRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>>;

    /// What [`MusicSource::music`] would charge for `request`, before
    /// generating it (for the Video Budget estimate).
    fn quote(&self, request: &MusicRequest) -> Cost;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicRequest {
    /// The Story's mood.
    pub mood: String,
    /// How long the music must last, in milliseconds. A shorter track is
    /// looped by the Compositor.
    pub duration_ms: u32,
}

/// The real adapter: ElevenLabs Music (`POST /v1/music`) composes an
/// instrumental track from a prompt built on the Story's mood, as long as
/// the voiced Story (within what the model composes). The answer is the
/// audio itself.
#[derive(Clone)]
pub struct ElevenLabsMusic {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
    price_per_minute: Cost,
}

/// Composing takes a while, longer for long tracks.
const TIMEOUT: Duration = Duration::from_secs(300);

impl ElevenLabsMusic {
    pub const MODEL: &'static str = "music_v1";
    /// 128 kbit/s MP3, which every plan may request.
    pub const OUTPUT_FORMAT: &'static str = "mp3_44100_128";
    /// The shortest track ElevenLabs composes.
    pub const MIN_LENGTH_MS: u32 = 3_000;
    /// The longest track ElevenLabs composes; longer Stories loop it.
    pub const MAX_LENGTH_MS: u32 = 600_000;
    /// What a minute of music costs through the API. Change it with
    /// [`ElevenLabsMusic::with_price_per_minute`].
    pub const PRICE_PER_MINUTE: Cost = Cost::from_cents(15);

    /// `base_url` is the ElevenLabs API, e.g. `https://api.elevenlabs.io`;
    /// the API key comes from `keys` on every call.
    pub fn new(base_url: &str, keys: Arc<dyn KeyStore>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
            keys,
            price_per_minute: Self::PRICE_PER_MINUTE,
        }
    }

    /// Prices each track at `price` per minute.
    pub fn with_price_per_minute(mut self, price: Cost) -> Self {
        self.price_per_minute = price;
        self
    }

    /// The length asked of ElevenLabs for music that must last
    /// `duration_ms`.
    pub fn length_ms(duration_ms: u32) -> u32 {
        duration_ms.clamp(Self::MIN_LENGTH_MS, Self::MAX_LENGTH_MS)
    }

    /// What music that must last `duration_ms` costs at `per_minute`.
    pub fn price(per_minute: Cost, duration_ms: u32) -> Cost {
        let length = i64::from(Self::length_ms(duration_ms));
        Cost::from_micros(per_minute.micros().saturating_mul(length) / 60_000)
    }

    async fn compose(&self, request: &MusicRequest) -> Result<Billed<Media>, ProviderError> {
        let key = self
            .keys
            .account_key(Provider::ElevenLabs)
            .await?
            .ok_or_else(|| ProviderError::fatal("no ElevenLabs API key is saved"))?;
        self.compose_with(&key.key, request)
            .await
            .map_err(|error| key.tag(error))
    }

    async fn compose_with(
        &self,
        key: &str,
        request: &MusicRequest,
    ) -> Result<Billed<Media>, ProviderError> {
        let length = Self::length_ms(request.duration_ms);
        let response = self
            .client
            .post(format!("{}/v1/music", self.base_url))
            .query(&[("output_format", Self::OUTPUT_FORMAT)])
            .header("xi-api-key", key)
            .json(&serde_json::json!({
                "prompt": prompt(&request.mood),
                "music_length_ms": length,
                "model_id": Self::MODEL,
                "force_instrumental": true,
            }))
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|_| ProviderError::retryable("ElevenLabs broke off its answer"))?;
        if !status.is_success() {
            return Err(refusal("the music", status, &bytes, key));
        }
        if bytes.is_empty() {
            return Err(ProviderError::retryable(
                "ElevenLabs answered without any music",
            ));
        }
        Ok(Billed::new(
            Media {
                bytes: bytes.to_vec(),
                extension: "mp3",
            },
            Provider::ElevenLabs,
            Self::price(self.price_per_minute, length),
        ))
    }
}

impl MusicSource for ElevenLabsMusic {
    fn music<'a>(
        &'a self,
        request: &'a MusicRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.compose(request))
    }

    fn quote(&self, request: &MusicRequest) -> Cost {
        Self::price(self.price_per_minute, request.duration_ms)
    }
}

impl std::fmt::Debug for ElevenLabsMusic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElevenLabsMusic")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

/// The composition prompt: a bed for the Story's mood that stays out of
/// the narration's way.
fn prompt(mood: &str) -> String {
    format!(
        "Instrumental background music for a short narrated video. Mood: {}. \
         Keep it steady and unobtrusive under a speaking voice: no vocals, no sudden \
         drops or loud hits, and an ending that loops smoothly.",
        mood.trim()
    )
}

/// A request that got no answer, described without its URL or key.
pub(crate) fn request_failed(error: &reqwest::Error) -> ProviderError {
    let reason = if error.is_timeout() {
        "ElevenLabs did not answer in time"
    } else if error.is_connect() {
        "could not connect to ElevenLabs"
    } else {
        "the request to ElevenLabs failed"
    };
    ProviderError::retryable(reason)
}

/// An error answer to a request for `what` (e.g. `the music`): busy or
/// down is worth retrying; a refused key, a refused prompt, or an invalid
/// request is not; an exhausted quota (`quota_exceeded`) is out of credit.
pub(crate) fn refusal(what: &str, status: StatusCode, body: &[u8], key: &str) -> ProviderError {
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let message = format!(
        "ElevenLabs refused {what}: {}",
        redact(&describe(status, &json), key)
    );
    if json.pointer("/detail/status").and_then(Value::as_str) == Some("quota_exceeded") {
        return ProviderError::out_of_credit(Provider::ElevenLabs, message);
    }
    ProviderError::from_status(status, message)
}

/// The status and message; validation errors list each field and why.
fn describe(status: StatusCode, json: &Value) -> String {
    let Some(problems) = json.get("detail").and_then(Value::as_array) else {
        return reason(status, json);
    };
    let problems: Vec<String> = problems
        .iter()
        .filter_map(|problem| {
            let message = problem.get("msg")?.as_str()?;
            let field = problem
                .get("loc")
                .and_then(Value::as_array)
                .and_then(|loc| loc.last())
                .and_then(Value::as_str);
            Some(match field {
                Some(field) => format!("{field}: {message}"),
                None => message.to_owned(),
            })
        })
        .collect();
    let status_line = reason(status, &Value::Null);
    if problems.is_empty() {
        status_line
    } else {
        format!("{status_line}: {}", problems.join("; "))
    }
}
