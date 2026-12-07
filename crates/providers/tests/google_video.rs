//! Seam 2: the Google Gemini video adapter (Omni Flash) against a local
//! mock HTTP server (spec #54, US 12–15). One `POST /v1beta/interactions`
//! per Motion Clip, the Scene's still as the first frame. A 360p clip
//! comes back inline as base64; a 720p clip is asked for by `uri`, and the
//! file is polled until ACTIVE, then downloaded.
//!
//! The inline response follows the example on Google's video page; the
//! `uri` response and the File bodies follow the Omni page and the Files
//! API reference, which give field names but no full example. Error bodies
//! follow the documented `{"error": {"code", "message"}}`.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use providers::keys::{BoxFuture, ProviderEndpoints};
use providers::video::{GoogleVideo, VideoGenerator, VideoRequest};
use providers::{Cost, KeyStore, Media, Provider, ProviderError};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "AIzaSyD-test-0123456789abcdefXk2Q";
const INTERACTIONS: &str = "/v1beta/interactions";
const FILE: &str = "/v1beta/files/omniclip720p01";
const DOWNLOAD: &str = "/v1beta/files/omniclip720p01:download";
/// What the recorded inline `video` block decodes to.
const INLINE_CLIP: &[u8] = b"\0\0\0\x18ftypmp42omni-flash-clip";
/// What the recorded file downloads as.
const URI_CLIP: &[u8] = b"\0\0\0\x18ftypmp42omni-flash-720p-by-uri";
const OMNI_360P: &str = "gemini-omni-1.2-flash@360p";
const OMNI_720P: &str = "gemini-omni-1.2-flash@720p";

struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        assert_eq!(provider, Provider::Google);
        Box::pin(std::future::ready(Ok(self.0.map(str::to_owned))))
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn video(server: &MockServer, key: Option<&'static str>) -> GoogleVideo {
    GoogleVideo::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(key)),
    )
    .with_polling(Duration::from_millis(10), Duration::from_secs(5))
}

fn first_frame() -> Media {
    Media {
        bytes: b"\x89PNG\r\n\x1a\nscene-still".to_vec(),
        extension: "png",
    }
}

fn clip_request(model: &str, duration: Duration) -> VideoRequest {
    VideoRequest {
        prompt: "Kabut bergerak pelan di atas jembatan, lampu berkedip".into(),
        style: "cinematic film still, low-key lighting".into(),
        model: model.into(),
        image: first_frame(),
        duration,
        width: 1080,
        height: 1920,
    }
}

fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

async fn mount_interaction(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path(INTERACTIONS))
        .and(header("x-goog-api-key", KEY))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

/// The JSON bodies of the interactions the adapter sent, oldest first.
async fn sent_bodies(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == INTERACTIONS)
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

#[tokio::test]
async fn a_5_second_clip_at_360p_sends_the_first_frame_before_the_prompt_and_comes_back_inline() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_inline.json"),
        ),
    )
    .await;

    let billed = video(&server, Some(KEY))
        .generate(&clip_request(OMNI_360P, Duration::from_secs(5)))
        .await
        .unwrap();

    assert_eq!(
        sent_bodies(&server).await,
        vec![json!({
            "model": "gemini-omni-1.2-flash",
            "input": [
                {
                    "type": "image",
                    "mime_type": "image/png",
                    "data": base64(b"\x89PNG\r\n\x1a\nscene-still"),
                },
                {
                    "type": "text",
                    "text": "Kabut bergerak pelan di atas jembatan, lampu berkedip\n\n\
                             Style: cinematic film still, low-key lighting",
                },
            ],
            "response_format": {
                "type": "video",
                "aspect_ratio": "9:16",
                "duration": "5s",
                "resolution": "360p",
            },
        })]
    );
    assert_eq!(billed.value.bytes, INLINE_CLIP);
    assert_eq!(billed.value.extension, "mp4");
    assert_eq!(billed.provider, Provider::Google);
    // 5 s at $0.023 a second.
    assert_eq!(billed.cost, Cost::from_micros(115_000));
}

/// Answers `files.get` with PROCESSING `processing` times, then ACTIVE,
/// and the download with [`URI_CLIP`]; every call carries the key header.
async fn mount_file(server: &MockServer, processing: u64) {
    if processing > 0 {
        Mock::given(method("GET"))
            .and(path(FILE))
            .and(header("x-goog-api-key", KEY))
            .respond_with(recorded(
                200,
                include_str!("recorded/google/file_processing.json"),
            ))
            .up_to_n_times(processing)
            .with_priority(1)
            .mount(server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(FILE))
        .and(header("x-goog-api-key", KEY))
        .respond_with(recorded(
            200,
            include_str!("recorded/google/file_active.json"),
        ))
        .with_priority(2)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(DOWNLOAD))
        .and(query_param("alt", "media"))
        .and(header("x-goog-api-key", KEY))
        .respond_with(ResponseTemplate::new(200).set_body_raw(URI_CLIP.to_vec(), "video/mp4"))
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_720p_clip_is_asked_for_by_uri_polled_until_active_and_downloaded() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_uri.json"),
        ),
    )
    .await;
    mount_file(&server, 2).await;
    let adapter = video(&server, Some(KEY));
    let request = clip_request(OMNI_720P, Duration::from_secs(5));

    let quoted = adapter.quote(OMNI_720P, request.duration);
    let billed = adapter.generate(&request).await.unwrap();

    let body = &sent_bodies(&server).await[0];
    assert_eq!(
        body["response_format"],
        json!({
            "type": "video",
            "aspect_ratio": "9:16",
            "duration": "5s",
            "resolution": "720p",
            "delivery": "uri",
        })
    );
    assert_eq!(
        body["store"], true,
        "URI delivery needs the interaction stored"
    );
    assert_eq!(billed.value.bytes, URI_CLIP);
    assert_eq!(billed.value.extension, "mp4");
    // 5 s at $0.07 a second.
    assert_eq!(billed.cost, Cost::from_cents(35));
    assert_eq!(quoted, billed.cost);
    let requests = server.received_requests().await.unwrap();
    let file_checks = requests
        .iter()
        .filter(|request| request.url.path() == FILE)
        .count();
    assert_eq!(file_checks, 3, "twice PROCESSING, then ACTIVE");
    assert!(
        requests
            .iter()
            .all(|request| !request.url.as_str().contains(KEY)),
        "the key goes in the header, never in a URL"
    );
}

#[tokio::test]
async fn an_inline_answer_to_a_uri_request_is_used_as_is() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_inline.json"),
        ),
    )
    .await;

    let billed = video(&server, Some(KEY))
        .generate(&clip_request(OMNI_720P, Duration::from_secs(5)))
        .await
        .unwrap();

    assert_eq!(billed.value.bytes, INLINE_CLIP);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_file_that_fails_processing_is_retried() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_uri.json"),
        ),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(FILE))
        .respond_with(recorded(
            200,
            include_str!("recorded/google/file_failed.json"),
        ))
        .mount(&server)
        .await;

    let error = video(&server, Some(KEY))
        .generate(&clip_request(OMNI_720P, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert_eq!(
        error.message,
        "Google Gemini: the generated file failed processing: Video processing failed."
    );
}

#[tokio::test]
async fn a_file_still_processing_at_the_deadline_is_retried() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_uri.json"),
        ),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(FILE))
        .respond_with(recorded(
            200,
            include_str!("recorded/google/file_processing.json"),
        ))
        .mount(&server)
        .await;

    let error = video(&server, Some(KEY))
        .with_polling(Duration::from_millis(10), Duration::from_millis(50))
        .generate(&clip_request(OMNI_720P, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(error.message.contains("not ready in time"), "{error:?}");
}

#[tokio::test]
async fn the_clip_is_asked_for_at_the_length_rounded_up_to_whole_seconds_from_3_to_15() {
    let cases = [
        (Duration::from_millis(4_200), "5s", 5),
        (Duration::from_secs(7), "7s", 7),
        (Duration::from_millis(1_500), "3s", 3),
        (Duration::from_millis(14_001), "15s", 15),
        (Duration::from_secs(22), "15s", 15),
    ];
    for (duration, asked, seconds) in cases {
        let server = MockServer::start().await;
        mount_interaction(
            &server,
            recorded(
                200,
                include_str!("recorded/google/interaction_video_inline.json"),
            ),
        )
        .await;
        let adapter = video(&server, Some(KEY));

        let billed = adapter
            .generate(&clip_request(OMNI_360P, duration))
            .await
            .unwrap();

        assert_eq!(
            sent_bodies(&server).await[0]["response_format"]["duration"],
            asked,
            "{duration:?}"
        );
        // Billed for the seconds asked for, at $0.023 a second.
        assert_eq!(
            billed.cost,
            Cost::from_micros(23_000 * seconds),
            "{duration:?}"
        );
        assert_eq!(adapter.quote(OMNI_360P, duration), billed.cost);
    }
}

#[tokio::test]
async fn a_horizontal_niche_asks_for_16_9() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_inline.json"),
        ),
    )
    .await;

    video(&server, Some(KEY))
        .generate(&VideoRequest {
            width: 1920,
            height: 1080,
            ..clip_request(OMNI_360P, Duration::from_secs(5))
        })
        .await
        .unwrap();

    assert_eq!(
        sent_bodies(&server).await[0]["response_format"]["aspect_ratio"],
        "16:9"
    );
}

#[tokio::test]
async fn the_longest_clip_is_15_seconds() {
    let server = MockServer::start().await;
    let adapter = video(&server, Some(KEY));

    for model in [OMNI_360P, OMNI_720P] {
        assert_eq!(adapter.longest_clip(model), Duration::from_secs(15));
    }
}

/// The refusal of an interaction answered with `status` and `body`.
async fn refusal(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    mount_interaction(&server, recorded(status, body)).await;
    video(&server, Some(KEY))
        .generate(&clip_request(OMNI_360P, Duration::from_secs(5)))
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_depleted_prepay_balance_a_spend_cap_or_the_free_tier_is_out_of_credit_and_not_retried() {
    for (status, body) in [
        (402, include_str!("recorded/google/payment_required.json")),
        (429, include_str!("recorded/google/spend_cap.json")),
        (429, include_str!("recorded/google/free_tier.json")),
    ] {
        let error = refusal(status, body).await;

        assert!(!error.retryable, "{status}: {error:?}");
        assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
    }
}

#[tokio::test]
async fn a_per_minute_rate_limit_a_daily_quota_or_an_outage_is_retried() {
    for (status, body) in [
        (429, include_str!("recorded/google/rate_limited.json")),
        (429, include_str!("recorded/google/quota_exceeded.json")),
        (503, include_str!("recorded/google/unavailable.json")),
    ] {
        let error = refusal(status, body).await;

        assert!(error.retryable, "{status}: {error:?}");
        assert_eq!(error.out_of_credit, None, "{error:?}");
    }
}

#[tokio::test]
async fn a_rejected_or_unpermitted_key_is_fatal() {
    for (status, body) in [
        (401, include_str!("recorded/google/unauthorized.json")),
        (403, include_str!("recorded/google/permission_denied.json")),
    ] {
        let error = refusal(status, body).await;

        assert!(!error.retryable, "{status}: {error:?}");
        assert_eq!(error.out_of_credit, None, "{error:?}");
        assert!(error.message.starts_with("Google Gemini: "), "{error:?}");
    }
}

#[tokio::test]
async fn running_out_of_credit_while_downloading_is_out_of_credit_too() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_uri.json"),
        ),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(FILE))
        .respond_with(recorded(
            402,
            include_str!("recorded/google/payment_required.json"),
        ))
        .mount(&server)
        .await;

    let error = video(&server, Some(KEY))
        .generate(&clip_request(OMNI_720P, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
}

#[tokio::test]
async fn an_answer_without_a_video_is_retried() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_video_text_only.json"),
        ),
    )
    .await;

    let error = video(&server, Some(KEY))
        .generate(&clip_request(OMNI_360P, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert_eq!(
        error.message,
        "Google Gemini: the interaction returned no video: I can't animate that image."
    );
}

#[tokio::test]
async fn without_a_saved_key_nothing_is_sent() {
    let server = MockServer::start().await;

    let error = video(&server, None)
        .generate(&clip_request(OMNI_360P, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert_eq!(error.message, "no Google Gemini API key is saved");
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_model_or_resolution_is_refused_without_a_call() {
    let server = MockServer::start().await;
    let adapter = video(&server, Some(KEY));

    for model in [
        "gemini-omni-1.2-flash",
        "gemini-omni-1.2-flash@1080p",
        "gemini-omni-1.2-flash@360P",
        "gemini-omni-1.1-flash@360p",
    ] {
        let error = adapter
            .generate(&clip_request(model, Duration::from_secs(5)))
            .await
            .unwrap_err();

        assert!(!error.retryable, "{model}: {error:?}");
        assert_eq!(adapter.quote(model, Duration::from_secs(5)), Cost::ZERO);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn list_prices_follow_googles_table() {
    use providers::video::list_price;

    // Per 5 s clip: $0.023 a second at 360p, $0.07 at 720p.
    assert_eq!(
        list_price("google:gemini-omni-1.2-flash@360p", Duration::from_secs(5)),
        Some(Cost::from_micros(115_000))
    );
    assert_eq!(
        list_price("google:gemini-omni-1.2-flash@720p", Duration::from_secs(5)),
        Some(Cost::from_cents(35))
    );
    // A 2 s request is asked for (and priced) at 3 s.
    assert_eq!(
        list_price("google:gemini-omni-1.2-flash@720p", Duration::from_secs(2)),
        Some(Cost::from_cents(21))
    );
}
