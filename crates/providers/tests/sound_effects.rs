//! Seam 2: generating Sound Effects with ElevenLabs (spec #1, US 79)
//! against a local mock HTTP server serving recorded responses: the
//! request made from the Sound Effect the writer marked, the audio
//! returned, the reported cost, and which failures are worth retrying.

use std::sync::Arc;

use providers::sound_effects::{ElevenLabsSoundEffects, SoundEffectRequest, SoundEffects};
use providers::{Billed, BoxFuture, Cost, KeyStore, Provider, ProviderError};
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const KEY: &str = "sk_3f9a1c0d2e4b5a6978c1d2e3f4a5b6c7d8e9f0a1b2c3";
const MP3: &[u8] = include_bytes!("recorded/elevenlabs/sound_effect.mp3");

/// The Operator's saved keys: an ElevenLabs key, or none.
struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = (provider == Provider::ElevenLabs)
            .then_some(self.0)
            .flatten()
            .map(str::to_owned);
        Box::pin(std::future::ready(Ok(key)))
    }
}

fn sound_effects(server: &MockServer) -> ElevenLabsSoundEffects {
    ElevenLabsSoundEffects::new(&server.uri(), Arc::new(Keys(Some(KEY))))
}

fn effect(description: &str, duration_ms: u32) -> SoundEffectRequest {
    SoundEffectRequest {
        description: description.into(),
        duration_ms,
    }
}

fn audio(credits: Option<&str>) -> ResponseTemplate {
    let template = ResponseTemplate::new(200).set_body_raw(MP3.to_vec(), "audio/mpeg");
    match credits {
        Some(credits) => template.insert_header("character-cost", credits),
        None => template,
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

/// The JSON body ElevenLabs was sent.
fn sent(request: &Request) -> serde_json::Value {
    serde_json::from_slice(&request.body).unwrap_or_default()
}

#[tokio::test]
async fn a_sound_effect_is_generated_from_its_description_at_its_length() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/sound-generation"))
        .and(query_param("output_format", "mp3_44100_128"))
        .and(header("xi-api-key", KEY))
        .and(body_partial_json(serde_json::json!({
            "model_id": "eleven_text_to_sound_v2",
            "duration_seconds": 2.5,
        })))
        .and(|request: &Request| {
            sent(request)["text"]
                .as_str()
                .is_some_and(|text| text.contains("Pintu besi berderit"))
        })
        .respond_with(audio(Some("100")))
        .expect(1)
        .mount(&server)
        .await;

    let Billed {
        value: audio,
        provider,
        cost,
        ..
    } = sound_effects(&server)
        .sound_effect(&effect("Pintu besi berderit", 2_500))
        .await
        .unwrap();

    assert_eq!(provider, Provider::ElevenLabs);
    assert_eq!(audio.extension, "mp3");
    assert_eq!(audio.bytes, MP3);
    // 100 credits at $0.30 per 1,000.
    assert_eq!(cost, Cost::from_micros(30_000));
}

#[tokio::test]
async fn without_a_reported_cost_the_length_is_priced_at_40_credits_a_second() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(audio(None))
        .mount(&server)
        .await;

    let billed = sound_effects(&server)
        .sound_effect(&effect("Langkah kaki di lorong", 2_000))
        .await
        .unwrap();

    // 80 credits at $0.30 per 1,000.
    assert_eq!(billed.cost, Cost::from_micros(24_000));
    // 40 credits at $0.60 per 1,000.
    assert_eq!(
        ElevenLabsSoundEffects::price(Cost::from_cents(60), 1_000),
        Cost::from_micros(24_000)
    );
}

#[tokio::test]
async fn the_price_per_1000_credits_can_be_changed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(audio(Some("200")))
        .mount(&server)
        .await;

    let billed = sound_effects(&server)
        .with_price_per_1000_credits(Cost::from_cents(10))
        .sound_effect(&effect("Petir", 5_000))
        .await
        .unwrap();

    assert_eq!(billed.cost, Cost::from_cents(2));
}

#[tokio::test]
async fn the_length_asked_for_stays_within_what_elevenlabs_generates() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_partial_json(
            serde_json::json!({ "duration_seconds": 0.5 }),
        ))
        .respond_with(audio(None))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(body_partial_json(
            serde_json::json!({ "duration_seconds": 30.0 }),
        ))
        .respond_with(audio(None))
        .expect(1)
        .mount(&server)
        .await;

    let short = sound_effects(&server)
        .sound_effect(&effect("Klik", 100))
        .await
        .unwrap();
    // 20 credits for the half second asked.
    assert_eq!(short.cost, Cost::from_micros(6_000));
    sound_effects(&server)
        .sound_effect(&effect("Hujan deras", 90_000))
        .await
        .unwrap();
}

async fn failure(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(status, body))
        .mount(&server)
        .await;
    sound_effects(&server)
        .sound_effect(&effect("Notifikasi HP", 1_000))
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_refused_key_an_exhausted_quota_or_an_invalid_request_is_fatal() {
    let refused = failure(401, include_str!("recorded/elevenlabs/unauthorized.json")).await;
    assert_eq!(
        refused,
        ProviderError::fatal(
            "ElevenLabs refused the Sound Effect: 401 Unauthorized: Invalid API key"
        )
    );

    let quota = failure(401, include_str!("recorded/elevenlabs/quota_exceeded.json")).await;
    assert!(!quota.retryable, "{quota:?}");
    assert!(quota.message.contains("exceeds your quota"), "{quota:?}");
    assert_eq!(quota.out_of_credit, Some(Provider::ElevenLabs), "{quota:?}");

    let invalid = failure(
        422,
        include_str!("recorded/elevenlabs/sound_effect_validation_error.json"),
    )
    .await;
    assert!(!invalid.retryable, "{invalid:?}");
    assert!(invalid.message.contains("duration_seconds"), "{invalid:?}");
}

#[tokio::test]
async fn rate_limits_outages_and_empty_answers_are_retryable() {
    let busy = failure(
        429,
        include_str!("recorded/elevenlabs/too_many_concurrent_requests.json"),
    )
    .await;
    assert!(busy.retryable, "{busy:?}");

    let outage = failure(503, "").await;
    assert!(outage.retryable, "{outage:?}");

    let empty = failure(200, "").await;
    assert!(empty.retryable, "{empty:?}");
}

#[tokio::test]
async fn an_unreachable_provider_is_retryable() {
    let error = ElevenLabsSoundEffects::new("http://127.0.0.1:9", Arc::new(Keys(Some(KEY))))
        .sound_effect(&effect("Notifikasi HP", 1_000))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(!error.message.contains(KEY));
}

#[tokio::test]
async fn without_a_saved_key_nothing_is_sent_and_the_failure_is_fatal() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(audio(None))
        .expect(0)
        .mount(&server)
        .await;

    let error = ElevenLabsSoundEffects::new(&server.uri(), Arc::new(Keys(None)))
        .sound_effect(&effect("Notifikasi HP", 1_000))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("ElevenLabs API key"), "{error:?}");
}
