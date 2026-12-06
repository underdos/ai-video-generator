//! Seam 2: word timings for a take (spec #41, US 23). The real Aligner,
//! ElevenLabs Forced Alignment, against a local mock HTTP server serving
//! recorded responses; the stand-in used for Dry Runs; and the
//! proportional split used when alignment fails or is unsure.

use std::sync::Arc;

use providers::alignment::{Aligned, Aligner, AlignmentRequest, ElevenLabsAligner, proportional};
use providers::speech::WordTiming;
use providers::stand_in::StandInAligner;
use providers::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const KEY: &str = "sk_3f9a1c0d2e4b5a6978c1d2e3f4a5b6c7d8e9f0a1b2c3";
const MP3: &[u8] = include_bytes!("recorded/elevenlabs/sound_effect.mp3");
const TEXT: &str = "Halo dunia, apa kabar?";

fn timing(word: &str, start_ms: u32, end_ms: u32) -> WordTiming {
    WordTiming {
        word: word.into(),
        start_ms,
        end_ms,
    }
}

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

fn aligner(server: &MockServer) -> ElevenLabsAligner {
    ElevenLabsAligner::new(&server.uri(), Arc::new(Keys(Some(KEY))))
}

fn take(text: &str, duration_ms: u32) -> AlignmentRequest {
    AlignmentRequest {
        audio: Media {
            bytes: MP3.to_vec(),
            extension: "mp3",
        },
        text: text.into(),
        language: "id".into(),
        duration_ms,
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

async fn answered(body: &str, request: &AlignmentRequest) -> Billed<Aligned> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(200, body))
        .mount(&server)
        .await;
    aligner(&server).align(request).await.unwrap()
}

/// Whether the multipart body has a part `name` holding `content`.
fn has_part(request: &Request, name: &str, content: &[u8]) -> bool {
    let body = &request.body;
    let marker = format!("name=\"{name}\"");
    let Some(at) = find(body, marker.as_bytes()) else {
        return false;
    };
    find(&body[at..], content).is_some()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[tokio::test]
async fn a_take_is_aligned_to_its_line_text_by_elevenlabs() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/forced-alignment"))
        .and(header("xi-api-key", KEY))
        .and(|request: &Request| {
            request
                .headers
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.starts_with("multipart/form-data"))
                && has_part(request, "text", TEXT.as_bytes())
                && has_part(request, "file", MP3)
        })
        .respond_with(recorded(
            200,
            include_str!("recorded/elevenlabs/forced_alignment.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let Billed {
        value, provider, ..
    } = aligner(&server).align(&take(TEXT, 2_100)).await.unwrap();

    assert_eq!(provider, Provider::ElevenLabs);
    assert!(value.confident, "{value:?}");
    assert_eq!(
        value.words,
        vec![
            timing("Halo", 120, 440),
            timing("dunia,", 470, 930),
            timing("apa", 1_180, 1_410),
            timing("kabar?", 1_440, 1_980),
        ]
    );
}

#[tokio::test]
async fn alignment_costs_20_cents_an_audio_hour_billed_by_the_second() {
    let body = include_str!("recorded/elevenlabs/forced_alignment.json");
    // 10 s of audio: $0.20 × 10 / 3600.
    let ten_seconds = answered(body, &take(TEXT, 10_000)).await;
    assert_eq!(ten_seconds.cost, Cost::from_micros(556));
    // 2.1 s is billed as 3 s.
    let short = answered(body, &take(TEXT, 2_100)).await;
    assert_eq!(short.cost, Cost::from_micros(167));
    assert_eq!(
        ElevenLabsAligner::price(Cost::from_cents(40), 3_600_000),
        Cost::from_cents(40)
    );
}

#[tokio::test]
async fn the_lines_own_words_are_kept_with_the_aligned_times() {
    // ElevenLabs may drop punctuation or send the spaces as words; the
    // Captions keep the script's words.
    let body = serde_json::json!({
        "characters": [],
        "words": [
            {"text": "Halo", "start": 0.12, "end": 0.44, "loss": 0.2},
            {"text": " ", "start": 0.44, "end": 0.47, "loss": 0.0},
            {"text": "dunia", "start": 0.47, "end": 0.93, "loss": 0.2},
            {"text": " ", "start": 0.93, "end": 1.18, "loss": 0.0},
            {"text": "apa", "start": 1.18, "end": 1.41, "loss": 0.2},
            {"text": "kabar", "start": 1.44, "end": 1.98, "loss": 0.2}
        ],
        "loss": 0.2
    })
    .to_string();

    let aligned = answered(&body, &take(TEXT, 2_100)).await.value;

    assert!(aligned.confident, "{aligned:?}");
    let words: Vec<&str> = aligned.words.iter().map(|w| w.word.as_str()).collect();
    assert_eq!(words, ["Halo", "dunia,", "apa", "kabar?"]);
    assert_eq!(aligned.words[1].start_ms, 470);
}

#[tokio::test]
async fn a_high_loss_or_words_that_do_not_match_the_line_are_not_trusted() {
    let unsure = answered(
        include_str!("recorded/elevenlabs/forced_alignment_high_loss.json"),
        &take(TEXT, 2_100),
    )
    .await;
    assert!(!unsure.value.confident, "{unsure:?}");
    // Paid for all the same.
    assert_eq!(unsure.cost, Cost::from_micros(167));

    let other_line = answered(
        include_str!("recorded/elevenlabs/forced_alignment.json"),
        &take("Halo dunia, apa kabar hari ini?", 2_100),
    )
    .await;
    assert!(!other_line.value.confident, "{other_line:?}");
}

#[tokio::test]
async fn times_past_the_end_of_the_take_are_kept_within_it() {
    let aligned = answered(
        include_str!("recorded/elevenlabs/forced_alignment.json"),
        &take(TEXT, 1_500),
    )
    .await
    .value;
    let last = aligned.words.last().unwrap();
    assert_eq!((last.start_ms, last.end_ms), (1_440, 1_500));
}

#[tokio::test]
async fn without_an_elevenlabs_key_alignment_fails_fatally_without_a_call() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(500, "{}"))
        .expect(0)
        .mount(&server)
        .await;

    let error = ElevenLabsAligner::new(&server.uri(), Arc::new(Keys(None)))
        .align(&take(TEXT, 2_000))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
}

async fn failure(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(status, body))
        .mount(&server)
        .await;
    aligner(&server)
        .align(&take(TEXT, 2_000))
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_refusal_is_fatal_and_an_outage_is_retryable() {
    let invalid = failure(
        422,
        include_str!("recorded/elevenlabs/forced_alignment_validation_error.json"),
    )
    .await;
    assert!(!invalid.retryable, "{invalid:?}");
    assert!(
        invalid.message.contains("text: Field required"),
        "{invalid:?}"
    );

    let refused = failure(401, include_str!("recorded/elevenlabs/unauthorized.json")).await;
    assert!(!refused.retryable, "{refused:?}");
    assert!(!refused.message.contains(KEY), "{refused:?}");

    let busy = failure(
        429,
        include_str!("recorded/elevenlabs/too_many_concurrent_requests.json"),
    )
    .await;
    assert!(busy.retryable, "{busy:?}");

    let garbled = failure(200, "<html>").await;
    assert!(garbled.retryable, "{garbled:?}");
}

#[tokio::test]
async fn the_stand_in_aligns_by_character_count_for_free() {
    let aligner = StandInAligner::new();

    let billed = aligner.align(&take("Raka ke sana", 1_000)).await.unwrap();

    assert_eq!(billed.cost, Cost::ZERO);
    assert!(billed.value.confident);
    assert_eq!(billed.value.words, proportional("Raka ke sana", 1_000));
    assert_eq!(aligner.requests().len(), 1);
}

#[test]
fn a_takes_duration_is_spread_over_its_words_by_their_length() {
    // 4 + 2 + 4 + 8 = 18 characters over 1.8 s: 100 ms a character.
    assert_eq!(
        proportional("Raka  ke  sana malamnya", 1_800),
        vec![
            timing("Raka", 0, 400),
            timing("ke", 400, 600),
            timing("sana", 600, 1_000),
            timing("malamnya", 1_000, 1_800),
        ]
    );
}

#[test]
fn a_text_without_words_has_no_timings() {
    assert!(proportional("  ", 1_000).is_empty());
}
