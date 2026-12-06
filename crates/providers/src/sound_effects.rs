//! Sound Effects: short non-speech sounds generated for the moments a
//! Story marks in its Scenes (US 79).
//!
//! [`ElevenLabsSoundEffects`] is the real adapter; the stand-in lives in
//! [`crate::stand_in`].

use std::sync::Arc;
use std::time::Duration;

use crate::music::{refusal, request_failed};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// Generates Sound Effects.
pub trait SoundEffects: Send + Sync + 'static {
    fn sound_effect<'a>(
        &'a self,
        request: &'a SoundEffectRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundEffectRequest {
    /// What it sounds like, in the writer's words, e.g. `Pintu besi
    /// berderit`.
    pub description: String,
    /// How long it lasts, in milliseconds.
    pub duration_ms: u32,
}

/// The real adapter: ElevenLabs sound effects (`POST
/// /v1/sound-generation`) turn the description into a sound of the asked
/// length. The answer is the audio itself.
#[derive(Clone)]
pub struct ElevenLabsSoundEffects {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
    price_per_1000_credits: Cost,
}

const TIMEOUT: Duration = Duration::from_secs(120);

impl ElevenLabsSoundEffects {
    pub const MODEL: &'static str = "eleven_text_to_sound_v2";
    /// 128 kbit/s MP3, which every plan may request.
    pub const OUTPUT_FORMAT: &'static str = "mp3_44100_128";
    /// The shortest sound ElevenLabs generates.
    pub const MIN_LENGTH_MS: u32 = 500;
    /// The longest sound ElevenLabs generates.
    pub const MAX_LENGTH_MS: u32 = 30_000;
    /// What a second of sound costs, in ElevenLabs credits.
    pub const CREDITS_PER_SECOND: u64 = 40;
    /// What 1,000 credits cost through the API (as for speech). Change it
    /// with [`ElevenLabsSoundEffects::with_price_per_1000_credits`].
    pub const PRICE_PER_1000_CREDITS: Cost = Cost::from_cents(30);
    /// How long a typical Sound Effect lasts, for estimates.
    pub const TYPICAL_LENGTH_MS: u32 = 2_000;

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
            price_per_1000_credits: Self::PRICE_PER_1000_CREDITS,
        }
    }

    /// Prices each Sound Effect at `price` per 1,000 credits.
    pub fn with_price_per_1000_credits(mut self, price: Cost) -> Self {
        self.price_per_1000_credits = price;
        self
    }

    /// The length asked of ElevenLabs for a Sound Effect of `duration_ms`.
    pub fn length_ms(duration_ms: u32) -> u32 {
        duration_ms.clamp(Self::MIN_LENGTH_MS, Self::MAX_LENGTH_MS)
    }

    /// What a Sound Effect of `duration_ms` costs at `per_1000_credits`.
    pub fn price(per_1000_credits: Cost, duration_ms: u32) -> Cost {
        let length = u64::from(Self::length_ms(duration_ms));
        let credits = (Self::CREDITS_PER_SECOND * length).div_ceil(1000);
        credit_cost(per_1000_credits, i64::try_from(credits).unwrap_or(i64::MAX))
    }

    /// What a typical Sound Effect costs at the list price.
    pub fn typical_cost() -> Cost {
        Self::price(Self::PRICE_PER_1000_CREDITS, Self::TYPICAL_LENGTH_MS)
    }

    async fn generate(&self, request: &SoundEffectRequest) -> Result<Billed<Media>, ProviderError> {
        let key = self
            .keys
            .api_key(Provider::ElevenLabs)
            .await?
            .ok_or_else(|| ProviderError::fatal("no ElevenLabs API key is saved"))?;
        let length = Self::length_ms(request.duration_ms);
        let response = self
            .client
            .post(format!("{}/v1/sound-generation", self.base_url))
            .query(&[("output_format", Self::OUTPUT_FORMAT)])
            .header("xi-api-key", &key)
            .json(&serde_json::json!({
                "text": request.description.trim(),
                "duration_seconds": f64::from(length) / 1000.0,
                "model_id": Self::MODEL,
            }))
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let credits = response
            .headers()
            .get("character-cost")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<i64>().ok());
        let bytes = response
            .bytes()
            .await
            .map_err(|_| ProviderError::retryable("ElevenLabs broke off its answer"))?;
        if !status.is_success() {
            return Err(refusal("the Sound Effect", status, &bytes, &key));
        }
        if bytes.is_empty() {
            return Err(ProviderError::retryable(
                "ElevenLabs answered without any sound",
            ));
        }
        let cost = match credits {
            Some(credits) => credit_cost(self.price_per_1000_credits, credits),
            None => Self::price(self.price_per_1000_credits, length),
        };
        Ok(Billed {
            value: Media {
                bytes: bytes.to_vec(),
                extension: "mp3",
            },
            provider: Provider::ElevenLabs,
            cost,
            estimate: None,
        })
    }
}

fn credit_cost(per_1000_credits: Cost, credits: i64) -> Cost {
    Cost::from_micros(per_1000_credits.micros().saturating_mul(credits) / 1000)
}

impl SoundEffects for ElevenLabsSoundEffects {
    fn sound_effect<'a>(
        &'a self,
        request: &'a SoundEffectRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.generate(request))
    }
}

impl std::fmt::Debug for ElevenLabsSoundEffects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ElevenLabsSoundEffects")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}
