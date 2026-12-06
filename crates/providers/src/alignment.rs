//! Word timings for audio that came with none, such as a Recorded Line's
//! take: when each word of the Line's text is spoken.
//!
//! [`Aligner`] is the capability; [`ElevenLabsAligner`] is its real adapter
//! (ElevenLabs Forced Alignment, chosen by the #44 spike in
//! `docs/research/azure-speech.md`) and the stand-in lives in
//! [`crate::stand_in`]. [`proportional`] is the fallback when alignment
//! fails or is unsure: it spreads the take's duration over the words in
//! proportion to their length in characters.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use crate::speech::WordTiming;
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// Finds when each word of a text is spoken in a recording of it.
pub trait Aligner: Send + Sync + 'static {
    fn align<'a>(
        &'a self,
        request: &'a AlignmentRequest,
    ) -> BoxFuture<'a, Result<Billed<Aligned>, ProviderError>>;
}

/// A recording and the text spoken in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignmentRequest {
    pub audio: Media,
    /// What is said, e.g. the Line's text.
    pub text: String,
    /// ISO 639-1 code of the text's language.
    pub language: String,
    /// How long the recording plays, in milliseconds.
    pub duration_ms: u32,
}

/// When the words of the text are spoken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aligned {
    /// The text's words, in order, each with its time in the recording.
    pub words: Vec<WordTiming>,
    /// Whether the timings can be trusted. An unsure alignment is paid
    /// for, but the caller should use [`proportional`] instead.
    pub confident: bool,
}

/// Timings for the words of `text` spoken over `duration_ms`, each word
/// lasting in proportion to its character count. The first word starts at
/// 0 and the last ends at `duration_ms`; none for a text without words.
pub fn proportional(text: &str, duration_ms: u32) -> Vec<WordTiming> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let total: u64 = words.iter().map(|word| chars(word)).sum();
    let mut spoken: u64 = 0;
    words
        .into_iter()
        .map(|word| {
            let at = |chars: u64| {
                u32::try_from(u64::from(duration_ms) * chars / total.max(1)).unwrap_or(duration_ms)
            };
            let start_ms = at(spoken);
            spoken += chars(word);
            WordTiming {
                word: word.to_owned(),
                start_ms,
                end_ms: at(spoken),
            }
        })
        .collect()
}

fn chars(word: &str) -> u64 {
    u64::try_from(word.chars().count()).unwrap_or(u64::MAX)
}

/// The real adapter: ElevenLabs Forced Alignment
/// (`POST /v1/forced-alignment`, multipart `file` + `text`), which returns
/// each word's start and end in seconds and an alignment loss. It uses the
/// Operator's ElevenLabs key.
///
/// The answer is trusted when it has one timed word per word of the text
/// and its average loss is at most [`ElevenLabsAligner::MAX_LOSS`]. The
/// text's own words are kept (with their punctuation), so Captions show the
/// Story's words.
#[derive(Clone)]
pub struct ElevenLabsAligner {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
    price_per_audio_hour: Cost,
}

/// A long take can take a while to upload and align.
const TIMEOUT: Duration = Duration::from_secs(120);

impl ElevenLabsAligner {
    /// What an hour of audio costs: the Speech to Text batch rate, billed
    /// per second (docs/research/azure-speech.md). Change it with
    /// [`ElevenLabsAligner::with_price_per_audio_hour`].
    pub const PRICE_PER_AUDIO_HOUR: Cost = Cost::from_cents(20);
    /// The highest average loss still trusted. The documented example
    /// answer has 0.21; set from live takes in #43.
    pub const MAX_LOSS: f64 = 1.0;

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
            price_per_audio_hour: Self::PRICE_PER_AUDIO_HOUR,
        }
    }

    /// Prices each call at `price` per hour of audio.
    pub fn with_price_per_audio_hour(mut self, price: Cost) -> Self {
        self.price_per_audio_hour = price;
        self
    }

    /// What aligning `duration_ms` of audio costs at `per_hour`, counting
    /// every started second.
    pub fn price(per_hour: Cost, duration_ms: u32) -> Cost {
        let seconds = i64::from(duration_ms.div_ceil(1000));
        let micros = per_hour.micros().saturating_mul(seconds);
        Cost::from_micros((micros + 1_800) / 3_600)
    }

    async fn call(&self, request: &AlignmentRequest) -> Result<Billed<Aligned>, ProviderError> {
        let key = self
            .keys
            .api_key(Provider::ElevenLabs)
            .await?
            .ok_or_else(|| ProviderError::fatal("no ElevenLabs API key is saved"))?;
        let file = reqwest::multipart::Part::bytes(request.audio.bytes.clone())
            .file_name(format!("take.{}", request.audio.extension))
            .mime_str(mime(request.audio.extension))
            .map_err(|_| ProviderError::fatal("the take has an unknown audio type"))?;
        let form = reqwest::multipart::Form::new()
            .part("file", file)
            .text("text", request.text.clone());
        let response = self
            .client
            .post(format!("{}/v1/forced-alignment", self.base_url))
            .header("xi-api-key", &key)
            .multipart(form)
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|_| ProviderError::retryable("ElevenLabs broke off its answer"))?;
        if !status.is_success() {
            return Err(crate::music::refusal(
                "the take",
                status,
                body.as_bytes(),
                &key,
            ));
        }
        let answer: Answer = serde_json::from_str(&body).map_err(|_| {
            ProviderError::retryable("ElevenLabs answered the alignment unexpectedly")
        })?;
        Ok(Billed::new(
            aligned(&answer, &request.text, request.duration_ms),
            Provider::ElevenLabs,
            Self::price(self.price_per_audio_hour, request.duration_ms),
        ))
    }
}

impl Aligner for ElevenLabsAligner {
    fn align<'a>(
        &'a self,
        request: &'a AlignmentRequest,
    ) -> BoxFuture<'a, Result<Billed<Aligned>, ProviderError>> {
        Box::pin(self.call(request))
    }
}

impl std::fmt::Debug for ElevenLabsAligner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElevenLabsAligner")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Answer {
    words: Vec<AnswerWord>,
    #[serde(default)]
    loss: Option<f64>,
}

#[derive(Deserialize)]
struct AnswerWord {
    text: String,
    start: f64,
    end: f64,
}

/// The text's words with the answer's times, kept within the take.
fn aligned(answer: &Answer, text: &str, duration_ms: u32) -> Aligned {
    let timed: Vec<&AnswerWord> = answer
        .words
        .iter()
        .filter(|word| !word.text.trim().is_empty())
        .collect();
    let story_words: Vec<&str> = text.split_whitespace().collect();
    let words: Vec<WordTiming> = story_words
        .iter()
        .zip(&timed)
        .map(|(word, timing)| {
            let start_ms = millis(timing.start).min(duration_ms);
            WordTiming {
                word: (*word).to_owned(),
                start_ms,
                end_ms: millis(timing.end).clamp(start_ms, duration_ms),
            }
        })
        .collect();
    let in_order = words
        .windows(2)
        .all(|pair| pair[0].start_ms <= pair[1].start_ms);
    let low_loss = answer
        .loss
        .is_none_or(|loss| loss.is_finite() && loss <= ElevenLabsAligner::MAX_LOSS);
    Aligned {
        confident: timed.len() == story_words.len()
            && !story_words.is_empty()
            && in_order
            && low_loss,
        words,
    }
}

fn millis(seconds: f64) -> u32 {
    // Saturates: negative or absurd times become 0 or u32::MAX.
    (seconds * 1000.0).round() as u32
}

fn mime(extension: &str) -> &'static str {
    match extension {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "webm" => "audio/webm",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        _ => "application/octet-stream",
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
