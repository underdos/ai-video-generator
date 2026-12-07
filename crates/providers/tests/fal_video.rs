//! Seam 2: the fal.ai video adapter against a local mock HTTP server
//! serving recorded responses (spec #1, US 60, 65, 70). A Motion Clip is an
//! async job on the fal.ai queue, made from the Scene's still: submit, poll
//! its status, fetch the result, then download the clip.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use providers::keys::{BoxFuture, ProviderEndpoints};
use providers::video::{FalVideo, VideoGenerator, VideoRequest};
use providers::{Cost, KeyStore, Media, Provider, ProviderError};
use serde_json::Value;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "4c1e2f3a-5b6c-4d7e-8f90-a1b2c3d4e5f6:9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d";
const KLING: &str = "fal-ai/kling-video/v2.1/standard/image-to-video";
const KLING_PRO: &str = "fal-ai/kling-video/v2.1/pro/image-to-video";
const HAILUO: &str = "fal-ai/minimax/hailuo-02/standard/image-to-video";
const SEEDANCE: &str = "fal-ai/bytedance/seedance/v1/pro/fast/image-to-video";
const REQUEST: &str = "/fal-ai/kling-video/requests/5d1e9c3b-7a2f-4e6d-b8c1-2f9a0e4d6b7c";
/// Not real files: the adapter passes the bytes through untouched.
const STILL: &[u8] = b"\x89PNG\r\n\x1a\nstill-bytes";
const CLIP: &[u8] = b"\x00\x00\x00\x18ftypmp42clip-bytes";

struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        assert_eq!(provider, Provider::Fal);
        Box::pin(std::future::ready(Ok(self.0.map(str::to_owned))))
    }
}

/// A recorded body with its URLs pointing at the mock server.
fn recorded(server: &MockServer, status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status)
        .set_body_raw(body.replace("{{base}}", &server.uri()), "application/json")
}

fn video(server: &MockServer, key: Option<&'static str>) -> FalVideo {
    FalVideo::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(key)),
    )
    .with_polling(Duration::from_millis(5), Duration::from_secs(5))
}

fn clip_request(model: &str, seconds: f64) -> VideoRequest {
    VideoRequest {
        prompt: "Kabut bergerak pelan di atas jembatan tua".into(),
        style: "cinematic film still, low-key lighting".into(),
        model: model.into(),
        image: Media {
            bytes: STILL.to_vec(),
            extension: "png",
        },
        duration: Duration::from_secs_f64(seconds),
        width: 1080,
        height: 1920,
    }
}

async fn mount_submit(server: &MockServer, model: &str, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path(format!("/{model}")))
        .and(header("authorization", format!("Key {KEY}").as_str()))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

/// The job is in progress once, then complete.
async fn mount_status(server: &MockServer) {
    let status = format!("{REQUEST}/status");
    Mock::given(method("GET"))
        .and(path(status.as_str()))
        .and(header("authorization", format!("Key {KEY}").as_str()))
        .respond_with(recorded(
            server,
            200,
            include_str!("recorded/fal/video_status_in_progress.json"),
        ))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(status.as_str()))
        .respond_with(recorded(
            server,
            200,
            include_str!("recorded/fal/video_status_completed.json"),
        ))
        .with_priority(2)
        .mount(server)
        .await;
}

async fn mount_result(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(REQUEST))
        .and(header("authorization", format!("Key {KEY}").as_str()))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

async fn mount_file(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/files/zebra/kling-output-3c9e.mp4"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(CLIP.to_vec(), "video/mp4"))
        .expect(1)
        .mount(server)
        .await;
}

/// Mounts a job that runs to the end and returns the recorded clip.
async fn mount_finished_job(server: &MockServer, model: &str) {
    let submitted = include_str!("recorded/fal/video_submitted.json");
    mount_submit(server, model, recorded(server, 200, submitted)).await;
    mount_status(server).await;
    let result = include_str!("recorded/fal/video_result_ok.json");
    mount_result(server, recorded(server, 200, result)).await;
    mount_file(server).await;
}

async fn submitted_body(server: &MockServer) -> Value {
    let requests = server.received_requests().await.unwrap();
    let submit = requests
        .iter()
        .find(|request| request.method.as_str() == "POST")
        .expect("the job was submitted");
    serde_json::from_slice(&submit.body).unwrap()
}

#[tokio::test]
async fn a_motion_clip_is_made_from_the_still_polled_until_complete_and_downloaded() {
    let server = MockServer::start().await;
    mount_finished_job(&server, KLING).await;

    let billed = video(&server, Some(KEY))
        .generate(&clip_request(KLING, 4.2))
        .await
        .unwrap();

    assert_eq!(billed.value.bytes, CLIP);
    assert_eq!(billed.value.extension, "mp4");
    assert_eq!(billed.provider, Provider::Fal);
    // Kling 2.1 Standard: $0.28 for 5 s, made in 5 s or 10 s clips.
    assert_eq!(billed.cost, Cost::from_cents(28));

    let body = submitted_body(&server).await;
    let prompt = body["prompt"].as_str().unwrap();
    assert!(prompt.contains("Kabut bergerak pelan"), "{prompt}");
    assert!(prompt.contains("cinematic film still"), "{prompt}");
    assert_eq!(body["duration"], "5", "the shortest length covering 4.2 s");
    let image = body["image_url"].as_str().unwrap();
    let encoded = image
        .strip_prefix("data:image/png;base64,")
        .expect("the still is sent as a data URI");
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap(),
        STILL
    );
    assert_eq!(body["aspect_ratio"], "9:16");
}

#[tokio::test]
async fn a_longer_scene_asks_for_the_next_clip_length_and_pays_for_it() {
    let server = MockServer::start().await;
    mount_finished_job(&server, KLING).await;
    let video = video(&server, Some(KEY));

    let billed = video.generate(&clip_request(KLING, 6.5)).await.unwrap();

    assert_eq!(submitted_body(&server).await["duration"], "10");
    // $0.28 for the first 5 s, then $0.056 per second.
    assert_eq!(billed.cost, Cost::from_cents(56));
    assert_eq!(
        video.quote(KLING, Duration::from_secs_f64(6.5)),
        Cost::from_cents(56)
    );
}

#[tokio::test]
async fn clip_lengths_and_prices_are_known_per_model_before_anything_is_made() {
    let server = MockServer::start().await;
    let video = video(&server, Some(KEY));

    assert_eq!(video.longest_clip(KLING), Duration::from_secs(10));
    assert_eq!(
        video.quote(KLING, Duration::from_secs(3)),
        Cost::from_cents(28)
    );
    // Kling 2.1 Pro: $0.49 for the first 5 s, then $0.098 per second.
    assert_eq!(video.longest_clip(KLING_PRO), Duration::from_secs(10));
    assert_eq!(
        video.quote(KLING_PRO, Duration::from_secs(5)),
        Cost::from_cents(49)
    );
    assert_eq!(
        video.quote(KLING_PRO, Duration::from_secs(8)),
        Cost::from_cents(98)
    );
    // Hailuo 02 Standard: $0.045 per second, made in 6 s or 10 s clips.
    assert_eq!(
        video.quote(HAILUO, Duration::from_secs(3)),
        Cost::from_micros(270_000)
    );
    // Longer than the longest clip: priced as the longest one.
    assert_eq!(
        video.quote(HAILUO, Duration::from_secs(14)),
        Cost::from_micros(450_000)
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_seedance_clip_asks_for_720p_at_the_scene_length_in_whole_seconds() {
    let server = MockServer::start().await;
    mount_finished_job(&server, SEEDANCE).await;
    let video = video(&server, Some(KEY));

    let billed = video.generate(&clip_request(SEEDANCE, 4.2)).await.unwrap();

    let body = submitted_body(&server).await;
    assert_eq!(body["duration"], "5", "4.2 s rounded up to whole seconds");
    assert_eq!(body["resolution"], "720p");
    assert_eq!(body["aspect_ratio"], "9:16");
    assert!(
        body["image_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    // $1 per million video tokens, tokens = 720 × 1280 × 24 fps × 5 s / 1024.
    assert_eq!(billed.cost, Cost::from_micros(108_000));
}

#[tokio::test]
async fn seedance_clips_are_two_to_twelve_seconds_priced_by_video_tokens() {
    let server = MockServer::start().await;
    let video = video(&server, Some(KEY));

    assert_eq!(video.longest_clip(SEEDANCE), Duration::from_secs(12));
    assert_eq!(
        video.quote(SEEDANCE, Duration::from_secs(5)),
        Cost::from_micros(108_000)
    );
    // Shorter than the shortest clip: a 2 s clip.
    assert_eq!(
        video.quote(SEEDANCE, Duration::from_secs_f64(1.2)),
        Cost::from_micros(43_200)
    );
    // Longer than the longest clip: priced as the longest one.
    assert_eq!(
        video.quote(SEEDANCE, Duration::from_secs(14)),
        Cost::from_micros(259_200)
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_refused_key_is_fatal_and_never_repeated() {
    let server = MockServer::start().await;
    let unauthorized = include_str!("recorded/fal/unauthorized.json");
    mount_submit(&server, KLING, recorded(&server, 401, unauthorized)).await;

    let error = video(&server, Some(KEY))
        .generate(&clip_request(KLING, 4.0))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("401"), "{error:?}");
    assert!(!error.message.contains(KEY));
}

#[tokio::test]
async fn an_exhausted_balance_is_out_of_credit() {
    let server = MockServer::start().await;
    let locked = include_str!("recorded/fal/user_locked.json");
    mount_submit(&server, KLING, recorded(&server, 403, locked)).await;

    let error = video(&server, Some(KEY))
        .generate(&clip_request(KLING, 4.0))
        .await
        .unwrap_err();

    assert_eq!(error.out_of_credit, Some(Provider::Fal), "{error:?}");
    assert!(!error.retryable, "{error:?}");
}

#[tokio::test]
async fn a_rate_limit_is_retryable() {
    let server = MockServer::start().await;
    let limited = include_str!("recorded/fal/rate_limited.json");
    mount_submit(&server, KLING, recorded(&server, 429, limited)).await;

    let error = video(&server, Some(KEY))
        .generate(&clip_request(KLING, 4.0))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn a_job_the_model_refuses_is_fatal() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/video_submitted.json");
    mount_submit(&server, KLING, recorded(&server, 200, submitted)).await;
    mount_status(&server).await;
    let invalid = include_str!("recorded/fal/validation_error.json");
    mount_result(&server, recorded(&server, 422, invalid)).await;

    let error = video(&server, Some(KEY))
        .generate(&clip_request(KLING, 4.0))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("422"), "{error:?}");
}

#[tokio::test]
async fn a_clip_still_rendering_at_the_deadline_is_retryable() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/video_submitted.json");
    mount_submit(&server, KLING, recorded(&server, 200, submitted)).await;
    Mock::given(method("GET"))
        .and(path(format!("{REQUEST}/status")))
        .respond_with(recorded(
            &server,
            200,
            include_str!("recorded/fal/video_status_in_progress.json"),
        ))
        .mount(&server)
        .await;
    let video = FalVideo::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(Some(KEY))),
    )
    .with_polling(Duration::from_millis(5), Duration::from_millis(60));

    let error = video.generate(&clip_request(KLING, 4.0)).await.unwrap_err();

    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn without_a_fal_key_nothing_is_sent() {
    let server = MockServer::start().await;

    let error = video(&server, None)
        .generate(&clip_request(KLING, 4.0))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(server.received_requests().await.unwrap().is_empty());
}
