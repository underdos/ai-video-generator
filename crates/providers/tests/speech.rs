//! Seam 2: voicing a Line with ElevenLabs (spec #1, US 51, 54) against a
//! local mock HTTP server serving recorded responses: the request, the
//! audio and per-word timestamps parsed from the character alignment, the
//! reported cost, and which failures are worth retrying.

use std::sync::Arc;

use providers::speech::{ElevenLabsSpeech, Speech, SpeechRequest, Voiced, WordTiming};
use providers::{Billed, BoxFuture, Cost, KeyStore, Provider, ProviderError};
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk_3f9a1c0d2e4b5a6978c1d2e3f4a5b6c7d8e9f0a1b2c3";
const VOICE: &str = "Xb7hH8MSUJpSbSDYk0k2";
const TEXT: &str = "Malam itu sunyi.";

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

fn speech(server: &MockServer) -> ElevenLabsSpeech {
    ElevenLabsSpeech::new(&server.uri(), Arc::new(Keys(Some(KEY))))
}

fn line(voice: &str) -> SpeechRequest {
    SpeechRequest {
        text: TEXT.into(),
        voice: voice.into(),
        language: "id".into(),
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

const VOICED: &str = include_str!("recorded/elevenlabs/speech_with_timestamps.json");

fn word(word: &str, start_ms: u32, end_ms: u32) -> WordTiming {
    WordTiming {
        word: word.into(),
        start_ms,
        end_ms,
    }
}

#[tokio::test]
async fn a_line_is_voiced_with_its_narrator_and_word_timestamps_come_from_the_alignment() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/v1/text-to-speech/{VOICE}/with-timestamps")))
        .and(query_param("output_format", "mp3_44100_128"))
        .and(header("xi-api-key", KEY))
        .and(body_partial_json(serde_json::json!({
            "text": TEXT,
            "model_id": "eleven_multilingual_v2",
        })))
        .respond_with(recorded(200, VOICED).insert_header("character-cost", "16"))
        .expect(1)
        .mount(&server)
        .await;

    let Billed {
        value: voiced,
        provider,
        cost,
        ..
    } = speech(&server).speak(&line(VOICE)).await.unwrap();

    assert_eq!(provider, Provider::ElevenLabs);
    let Voiced {
        audio,
        duration_ms,
        words,
    } = voiced;
    assert_eq!(audio.extension, "mp3");
    assert!(audio.bytes.starts_with(b"ID3"), "{audio:?}");
    assert_eq!(audio.bytes.len(), 58);
    assert_eq!(
        words,
        vec![
            word("Malam", 0, 418),
            word("itu", 476, 697),
            word("sunyi.", 755, 1312),
        ]
    );
    assert_eq!(duration_ms, 1312);
    // 16 characters at the default $0.30 per 1,000 characters.
    assert_eq!(cost, Cost::from_micros(4_800));
}

#[tokio::test]
async fn the_default_voice_speaks_when_the_niche_has_no_narrator_and_cost_follows_the_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/v1/text-to-speech/{}/with-timestamps",
            ElevenLabsSpeech::DEFAULT_VOICE
        )))
        .respond_with(recorded(200, VOICED))
        .expect(1)
        .mount(&server)
        .await;

    let billed = speech(&server)
        .with_price_per_1000_characters(Cost::from_cents(18))
        .speak(&line(""))
        .await
        .unwrap();

    // No character-cost header: the 16 characters of the text, at $0.18 per 1,000.
    assert_eq!(billed.cost, Cost::from_micros(2_880));
}

async fn failure(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(status, body))
        .mount(&server)
        .await;
    speech(&server).speak(&line(VOICE)).await.unwrap_err()
}

#[tokio::test]
async fn a_refused_key_an_exhausted_quota_or_an_unknown_voice_is_fatal() {
    let refused = failure(401, include_str!("recorded/elevenlabs/unauthorized.json")).await;
    assert_eq!(
        refused,
        ProviderError::fatal("ElevenLabs refused the Line: 401 Unauthorized: Invalid API key")
    );

    let quota = failure(401, include_str!("recorded/elevenlabs/quota_exceeded.json")).await;
    assert!(!quota.retryable, "{quota:?}");
    assert!(quota.message.contains("exceeds your quota"), "{quota:?}");
    assert_eq!(quota.out_of_credit, Some(Provider::ElevenLabs), "{quota:?}");

    let voice = failure(
        404,
        include_str!("recorded/elevenlabs/voice_not_found.json"),
    )
    .await;
    assert!(!voice.retryable, "{voice:?}");
    assert!(voice.message.contains("404 Not Found"), "{voice:?}");
}

#[tokio::test]
async fn rate_limits_outages_and_garbled_answers_are_retryable() {
    let busy = failure(
        429,
        include_str!("recorded/elevenlabs/too_many_concurrent_requests.json"),
    )
    .await;
    assert!(busy.retryable, "{busy:?}");
    assert!(busy.message.contains("Too many concurrent"), "{busy:?}");

    let outage = failure(503, "").await;
    assert!(outage.retryable, "{outage:?}");

    let garbled = failure(200, r#"{"audio_base64": 12}"#).await;
    assert!(garbled.retryable, "{garbled:?}");
}

#[tokio::test]
async fn an_unreachable_provider_is_retryable() {
    let error = ElevenLabsSpeech::new("http://127.0.0.1:9", Arc::new(Keys(Some(KEY))))
        .speak(&line(VOICE))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(!error.message.contains(KEY));
}

#[tokio::test]
async fn without_a_saved_key_nothing_is_sent_and_the_failure_is_fatal() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(200, VOICED))
        .expect(0)
        .mount(&server)
        .await;

    let error = ElevenLabsSpeech::new(&server.uri(), Arc::new(Keys(None)))
        .speak(&line(VOICE))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("ElevenLabs API key"), "{error:?}");
}
