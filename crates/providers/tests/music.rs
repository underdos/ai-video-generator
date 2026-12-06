//! Seam 2: generating Background Music with ElevenLabs Music (spec #1,
//! US 76) against a local mock HTTP server serving recorded responses: the
//! request made from the Story's mood and length, the audio returned, the
//! reported cost, and which failures are worth retrying.

use std::sync::Arc;

use providers::music::{ElevenLabsMusic, MusicRequest, MusicSource};
use providers::{Billed, BoxFuture, Cost, KeyStore, Provider, ProviderError};
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const KEY: &str = "sk_3f9a1c0d2e4b5a6978c1d2e3f4a5b6c7d8e9f0a1b2c3";
const MP3: &[u8] = include_bytes!("recorded/elevenlabs/music.mp3");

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

fn music(server: &MockServer) -> ElevenLabsMusic {
    ElevenLabsMusic::new(&server.uri(), Arc::new(Keys(Some(KEY))))
}

fn bed(mood: &str, duration_ms: u32) -> MusicRequest {
    MusicRequest {
        mood: mood.into(),
        duration_ms,
    }
}

fn audio() -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_raw(MP3.to_vec(), "audio/mpeg")
        .insert_header("song-id", "4kQ1oBfVx2mKcT9R")
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

/// The JSON body ElevenLabs was sent.
fn sent(request: &Request) -> serde_json::Value {
    serde_json::from_slice(&request.body).unwrap_or_default()
}

#[tokio::test]
async fn instrumental_music_is_composed_for_the_storys_mood_and_length() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/music"))
        .and(query_param("output_format", "mp3_44100_128"))
        .and(header("xi-api-key", KEY))
        .and(body_partial_json(serde_json::json!({
            "model_id": "music_v1",
            "music_length_ms": 45_000,
            "force_instrumental": true,
        })))
        .and(|request: &Request| {
            sent(request)["prompt"]
                .as_str()
                .is_some_and(|prompt| prompt.contains("tegang dan misterius"))
        })
        .respond_with(audio())
        .expect(1)
        .mount(&server)
        .await;

    let Billed {
        value: audio,
        provider,
        cost,
        ..
    } = music(&server)
        .music(&bed("tegang dan misterius", 45_000))
        .await
        .unwrap();

    assert_eq!(provider, Provider::ElevenLabs);
    assert_eq!(audio.extension, "mp3");
    assert_eq!(audio.bytes, MP3);
    // 45 seconds at $0.15 per minute.
    assert_eq!(cost, Cost::from_micros(112_500));
}

#[tokio::test]
async fn the_length_asked_for_stays_within_what_elevenlabs_composes_and_is_what_is_paid_for() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/music"))
        .and(body_partial_json(
            serde_json::json!({ "music_length_ms": 600_000 }),
        ))
        .respond_with(audio())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/music"))
        .and(body_partial_json(
            serde_json::json!({ "music_length_ms": 3_000 }),
        ))
        .respond_with(audio())
        .expect(1)
        .mount(&server)
        .await;

    // A 15-minute Story gets the longest track, looped by the Compositor.
    let long = music(&server).music(&bed("epik", 900_000)).await.unwrap();
    assert_eq!(long.cost, Cost::from_cents(150));
    let short = music(&server).music(&bed("epik", 1_200)).await.unwrap();
    assert_eq!(short.cost, Cost::from_micros(7_500));
    // The quote before generating is what is then paid.
    assert_eq!(
        music(&server).quote(&bed("epik", 900_000)),
        Cost::from_cents(150)
    );
    assert_eq!(
        music(&server).quote(&bed("epik", 1_200)),
        Cost::from_micros(7_500)
    );
}

#[tokio::test]
async fn the_price_per_minute_can_be_changed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(audio())
        .mount(&server)
        .await;

    let billed = music(&server)
        .with_price_per_minute(Cost::from_cents(60))
        .music(&bed("ceria", 30_000))
        .await
        .unwrap();

    assert_eq!(billed.cost, Cost::from_cents(30));
    assert_eq!(
        ElevenLabsMusic::price(ElevenLabsMusic::PRICE_PER_MINUTE, 60_000),
        Cost::from_cents(15)
    );
}

async fn failure(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(status, body))
        .mount(&server)
        .await;
    music(&server)
        .music(&bed("tegang", 30_000))
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_refused_key_an_exhausted_quota_or_a_refused_prompt_is_fatal() {
    let refused = failure(401, include_str!("recorded/elevenlabs/unauthorized.json")).await;
    assert_eq!(
        refused,
        ProviderError::fatal("ElevenLabs refused the music: 401 Unauthorized: Invalid API key")
    );

    let quota = failure(401, include_str!("recorded/elevenlabs/quota_exceeded.json")).await;
    assert!(!quota.retryable, "{quota:?}");
    assert!(quota.message.contains("exceeds your quota"), "{quota:?}");
    assert_eq!(quota.out_of_credit, Some(Provider::ElevenLabs), "{quota:?}");

    let prompt = failure(
        400,
        include_str!("recorded/elevenlabs/music_bad_prompt.json"),
    )
    .await;
    assert!(!prompt.retryable, "{prompt:?}");
    assert!(prompt.message.contains("cannot generate"), "{prompt:?}");

    let invalid = failure(
        422,
        include_str!("recorded/elevenlabs/music_validation_error.json"),
    )
    .await;
    assert!(!invalid.retryable, "{invalid:?}");
    assert!(invalid.message.contains("music_length_ms"), "{invalid:?}");
}

#[tokio::test]
async fn rate_limits_outages_and_empty_answers_are_retryable() {
    let busy = failure(
        429,
        include_str!("recorded/elevenlabs/too_many_concurrent_requests.json"),
    )
    .await;
    assert!(busy.retryable, "{busy:?}");
    assert!(busy.message.contains("Too many concurrent"), "{busy:?}");

    let outage = failure(503, "").await;
    assert!(outage.retryable, "{outage:?}");

    let empty = failure(200, "").await;
    assert!(empty.retryable, "{empty:?}");
}

#[tokio::test]
async fn an_unreachable_provider_is_retryable() {
    let error = ElevenLabsMusic::new("http://127.0.0.1:9", Arc::new(Keys(Some(KEY))))
        .music(&bed("tegang", 30_000))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(!error.message.contains(KEY));
}

#[tokio::test]
async fn without_a_saved_key_nothing_is_sent_and_the_failure_is_fatal() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(audio())
        .expect(0)
        .mount(&server)
        .await;

    let error = ElevenLabsMusic::new(&server.uri(), Arc::new(Keys(None)))
        .music(&bed("tegang", 30_000))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("ElevenLabs API key"), "{error:?}");
}
