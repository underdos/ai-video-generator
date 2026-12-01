//! Speech (ElevenLabs): voices one Line and reports when each word is
//! spoken, which drives Scene durations (ADR-0004) and Captions.
//!
//! [`ElevenLabsSpeech`] is the real adapter; the stand-in lives in
//! [`crate::stand_in`].

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use reqwest::StatusCode;
use serde::Deserialize;

use crate::keys::{reason, redact};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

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

/// The real adapter: ElevenLabs text to speech with timestamps
/// (`POST /v1/text-to-speech/{voice}/with-timestamps`), which returns the
/// audio and when each character is spoken; words are put together from
/// the characters.
#[derive(Clone)]
pub struct ElevenLabsSpeech {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
    price_per_1000_characters: Cost,
}

/// A long Line can take a while to voice.
const TIMEOUT: Duration = Duration::from_secs(90);

impl ElevenLabsSpeech {
    /// Speaks when a Niche has no Narrator voice: "George", a premade voice
    /// every ElevenLabs account has.
    pub const DEFAULT_VOICE: &'static str = "JBFqnCBsd6RMkjVDRZzb";
    /// The multilingual model: it speaks Indonesian and English and picks
    /// the language from the text.
    pub const MODEL: &'static str = "eleven_multilingual_v2";
    /// 128 kbit/s MP3, which every plan may request.
    pub const OUTPUT_FORMAT: &'static str = "mp3_44100_128";
    /// What 1,000 characters cost on the Creator plan. Change it with
    /// [`ElevenLabsSpeech::with_price_per_1000_characters`].
    pub const PRICE_PER_1000_CHARACTERS: Cost = Cost::from_cents(30);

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
            price_per_1000_characters: Self::PRICE_PER_1000_CHARACTERS,
        }
    }

    /// Prices each call at `price` per 1,000 characters.
    pub fn with_price_per_1000_characters(mut self, price: Cost) -> Self {
        self.price_per_1000_characters = price;
        self
    }

    async fn voice(&self, request: &SpeechRequest) -> Result<Billed<Voiced>, ProviderError> {
        let key = self
            .keys
            .api_key(Provider::ElevenLabs)
            .await?
            .ok_or_else(|| ProviderError::fatal("no ElevenLabs API key is saved"))?;
        let voice = match request.voice.trim() {
            "" => Self::DEFAULT_VOICE,
            voice => voice,
        };
        let response = self
            .client
            .post(format!(
                "{}/v1/text-to-speech/{voice}/with-timestamps",
                self.base_url
            ))
            .query(&[("output_format", Self::OUTPUT_FORMAT)])
            .header("xi-api-key", &key)
            .json(&serde_json::json!({ "text": request.text, "model_id": Self::MODEL }))
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let characters_billed = response
            .headers()
            .get("character-cost")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<i64>().ok());
        let body = response
            .text()
            .await
            .map_err(|_| ProviderError::retryable("ElevenLabs broke off its answer"))?;
        if !status.is_success() {
            return Err(refusal(status, &body, &key));
        }
        let voiced = parse(&body)?;
        let characters = characters_billed
            .unwrap_or_else(|| i64::try_from(request.text.chars().count()).unwrap_or(i64::MAX));
        let cost = Cost::from_micros(
            self.price_per_1000_characters
                .micros()
                .saturating_mul(characters)
                / 1000,
        );
        Ok(Billed {
            value: voiced,
            provider: Provider::ElevenLabs,
            cost,
        })
    }
}

impl Speech for ElevenLabsSpeech {
    fn speak<'a>(
        &'a self,
        request: &'a SpeechRequest,
    ) -> BoxFuture<'a, Result<Billed<Voiced>, ProviderError>> {
        Box::pin(self.voice(request))
    }
}

impl std::fmt::Debug for ElevenLabsSpeech {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElevenLabsSpeech")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

/// A request that got no answer, described without its URL or key.
fn request_failed(error: &reqwest::Error) -> ProviderError {
    let reason = if error.is_timeout() {
        "ElevenLabs did not answer in time"
    } else if error.is_connect() {
        "could not connect to ElevenLabs"
    } else {
        "the request to ElevenLabs failed"
    };
    ProviderError::retryable(reason)
}

/// An error answer: busy or down is worth retrying; a refused key, an
/// exhausted quota, or an unknown voice is not.
fn refusal(status: StatusCode, body: &str, key: &str) -> ProviderError {
    let json = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    let message = format!(
        "ElevenLabs refused the Line: {}",
        redact(&reason(status, &json), key)
    );
    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        ProviderError::retryable(message)
    } else {
        ProviderError::fatal(message)
    }
}

#[derive(Deserialize)]
struct Answer {
    audio_base64: String,
    alignment: Option<Alignment>,
}

/// When each character of the text is spoken, in seconds.
#[derive(Deserialize)]
struct Alignment {
    characters: Vec<String>,
    character_start_times_seconds: Vec<f64>,
    character_end_times_seconds: Vec<f64>,
}

fn parse(body: &str) -> Result<Voiced, ProviderError> {
    let garbled = || ProviderError::retryable("ElevenLabs answered with unexpected audio");
    let answer: Answer = serde_json::from_str(body).map_err(|_| garbled())?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(answer.audio_base64.as_bytes())
        .map_err(|_| garbled())?;
    if bytes.is_empty() {
        return Err(garbled());
    }
    let words = answer.alignment.as_ref().map(words).unwrap_or_default();
    let duration_ms = answer
        .alignment
        .as_ref()
        .and_then(|alignment| {
            alignment
                .character_end_times_seconds
                .iter()
                .copied()
                .reduce(f64::max)
        })
        .map(millis)
        .unwrap_or(0);
    Ok(Voiced {
        audio: Media {
            bytes,
            extension: "mp3",
        },
        duration_ms,
        words,
    })
}

/// Words are the runs of characters between whitespace; a word starts when
/// its first character starts and ends when its last one ends.
fn words(alignment: &Alignment) -> Vec<WordTiming> {
    let mut words = Vec::new();
    let mut current: Option<WordTiming> = None;
    let timed = alignment
        .characters
        .iter()
        .zip(&alignment.character_start_times_seconds)
        .zip(&alignment.character_end_times_seconds);
    for ((character, start), end) in timed {
        if character.trim().is_empty() {
            words.extend(current.take());
            continue;
        }
        let word = current.get_or_insert_with(|| WordTiming {
            word: String::new(),
            start_ms: millis(*start),
            end_ms: millis(*start),
        });
        word.word.push_str(character);
        word.end_ms = word.end_ms.max(millis(*end));
    }
    words.extend(current);
    words
}

fn millis(seconds: f64) -> u32 {
    // Saturates: negative or absurd times become 0 or u32::MAX.
    (seconds * 1000.0).round() as u32
}
