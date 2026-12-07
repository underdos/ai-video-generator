//! Seam 2: the fal.ai image adapter against a local mock HTTP server
//! serving recorded responses (spec #1, US 58). fal.ai runs every image as
//! an async job: submit to the queue, poll its status, fetch the result,
//! then download the file.

use std::sync::Arc;
use std::time::Duration;

use providers::image::{FalImages, ImageGenerator, ImageRequest};
use providers::keys::{BoxFuture, ProviderEndpoints};
use providers::{AccountKey, Cost, KeyStore, Media, Provider, ProviderAccountId, ProviderError};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "4c1e2f3a-5b6c-4d7e-8f90-a1b2c3d4e5f6:9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d";
const REQUEST: &str = "/fal-ai/flux-pro/requests/0a6b1c2d-3e4f-4a5b-8c6d-7e8f9a0b1c2d";
/// Not a real PNG: the adapter passes the bytes through untouched.
const STILL: &[u8] = b"\x89PNG\r\n\x1a\nstill-bytes";

/// The fal.ai key of Provider Account [`ACCOUNT`], if any.
struct Keys(Option<&'static str>);

const ACCOUNT: i64 = 3;

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        assert_eq!(provider, Provider::Fal);
        Box::pin(std::future::ready(Ok(self.0.map(str::to_owned))))
    }

    fn account_key(
        &self,
        provider: Provider,
    ) -> BoxFuture<'_, Result<Option<AccountKey>, ProviderError>> {
        assert_eq!(provider, Provider::Fal);
        Box::pin(std::future::ready(Ok(self.0.map(|key| AccountKey {
            key: key.to_owned(),
            account: Some(ProviderAccountId::from(ACCOUNT)),
        }))))
    }
}

/// A recorded body with its URLs pointing at the mock server.
fn recorded(server: &MockServer, status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status)
        .set_body_raw(body.replace("{{base}}", &server.uri()), "application/json")
}

fn images(server: &MockServer, key: Option<&'static str>) -> FalImages {
    FalImages::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(key)),
    )
    .with_polling(Duration::from_millis(5), Duration::from_secs(5))
}

fn still_request(model: &str) -> ImageRequest {
    ImageRequest {
        prompt: "Jembatan tua berkabut, lampu merah berkedip".into(),
        style: "cinematic film still, low-key lighting".into(),
        model: model.into(),
        width: 1080,
        height: 1920,
        references: Vec::new(),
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

/// The job is queued, then in progress, then complete.
async fn mount_status(server: &MockServer) {
    let status = format!("{REQUEST}/status");
    for (priority, body) in [
        (1, include_str!("recorded/fal/status_in_queue.json")),
        (2, include_str!("recorded/fal/status_in_progress.json")),
    ] {
        Mock::given(method("GET"))
            .and(path(status.as_str()))
            .and(header("authorization", format!("Key {KEY}").as_str()))
            .respond_with(recorded(server, 200, body))
            .up_to_n_times(1)
            .with_priority(priority)
            .mount(server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(status.as_str()))
        .respond_with(recorded(
            server,
            200,
            include_str!("recorded/fal/status_completed.json"),
        ))
        .with_priority(3)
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
        .and(path("/files/penguin/still-7f2c.png"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(STILL.to_vec(), "image/png"))
        .expect(1)
        .mount(server)
        .await;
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
async fn a_still_is_queued_polled_until_complete_and_downloaded() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(
        &server,
        "fal-ai/flux-pro/v1.1",
        recorded(&server, 200, submitted),
    )
    .await;
    mount_status(&server).await;
    let result = include_str!("recorded/fal/result_ok.json");
    mount_result(&server, recorded(&server, 200, result)).await;
    mount_file(&server).await;

    let billed = images(&server, Some(KEY))
        .generate(&still_request("fal-ai/flux-pro/v1.1"))
        .await
        .unwrap();

    assert_eq!(billed.value.bytes, STILL);
    assert_eq!(billed.value.extension, "png");
    assert_eq!(billed.provider, Provider::Fal);
    // $0.04 per megapixel. fal counts a megapixel as 1024×1024 pixels,
    // rounded up: 1080×1920 is 1.98 of them, billed as 2.
    assert_eq!(billed.cost, Cost::from_cents(8));

    let body = submitted_body(&server).await;
    let prompt = body["prompt"].as_str().unwrap();
    assert!(prompt.contains("Jembatan tua berkabut"), "{prompt}");
    assert!(prompt.contains("cinematic film still"), "{prompt}");
    assert_eq!(body["image_size"], json!({ "width": 1080, "height": 1920 }));
    assert_eq!(body["num_images"], 1);
    assert_eq!(body["output_format"], "png");

    let polls = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path().ends_with("/status"))
        .count();
    assert_eq!(polls, 3, "queued, in progress, completed");
}

#[tokio::test]
async fn the_ultra_model_is_sized_by_aspect_ratio_and_billed_per_image() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(
        &server,
        "fal-ai/flux-pro/v1.1-ultra",
        recorded(&server, 200, submitted),
    )
    .await;
    mount_status(&server).await;
    let result = include_str!("recorded/fal/result_ok.json");
    mount_result(&server, recorded(&server, 200, result)).await;
    mount_file(&server).await;
    let images = images(&server, Some(KEY));
    let request = still_request("fal-ai/flux-pro/v1.1-ultra");

    let billed = images.generate(&request).await.unwrap();

    assert_eq!(billed.cost, Cost::from_cents(6));
    assert_eq!(images.quote(&request), Cost::from_cents(6));
    let body = submitted_body(&server).await;
    assert_eq!(body["aspect_ratio"], "9:16");
    assert!(body.get("image_size").is_none(), "{body}");
}

fn with_references(mut request: ImageRequest) -> ImageRequest {
    request.references = vec![
        Media {
            bytes: b"mbah-sarmi".to_vec(),
            extension: "png",
        },
        Media {
            bytes: b"penumpang".to_vec(),
            extension: "jpg",
        },
    ];
    request
}

#[tokio::test]
async fn a_still_on_flux_2_dev_is_sized_in_pixels_and_billed_per_megapixel() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(&server, "fal-ai/flux-2", recorded(&server, 200, submitted)).await;
    mount_status(&server).await;
    let result = include_str!("recorded/fal/result_ok.json");
    mount_result(&server, recorded(&server, 200, result)).await;
    mount_file(&server).await;

    let billed = images(&server, Some(KEY))
        .generate(&still_request("fal-ai/flux-2"))
        .await
        .unwrap();

    assert_eq!(billed.value.bytes, STILL);
    // $0.012 per megapixel, 2 megapixels.
    assert_eq!(billed.cost, Cost::from_micros(24_000));
    let body = submitted_body(&server).await;
    assert_eq!(body["image_size"], json!({ "width": 1080, "height": 1920 }));
    assert_eq!(body["num_images"], 1);
    assert_eq!(body["output_format"], "png");
    assert!(body.get("image_urls").is_none(), "{body}");
}

#[tokio::test]
async fn a_still_with_character_references_is_made_by_seedream_4_5_edit_from_them() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(
        &server,
        "fal-ai/bytedance/seedream/v4.5/edit",
        recorded(&server, 200, submitted),
    )
    .await;
    mount_status(&server).await;
    let result = include_str!("recorded/fal/result_ok.json");
    mount_result(&server, recorded(&server, 200, result)).await;
    mount_file(&server).await;
    let images = images(&server, Some(KEY));
    let request = with_references(still_request("fal-ai/flux-2"));

    let billed = images.generate(&request).await.unwrap();

    assert_eq!(billed.value.bytes, STILL);
    // Seedream 4.5 Edit: $0.04 per image, whatever the size.
    assert_eq!(billed.cost, Cost::from_cents(4));
    assert_eq!(images.quote(&request), Cost::from_cents(4));
    let body = submitted_body(&server).await;
    assert_eq!(
        body["image_urls"],
        json!([
            "data:image/png;base64,bWJhaC1zYXJtaQ==",
            "data:image/jpeg;base64,cGVudW1wYW5n",
        ])
    );
    // Seedream makes at least 2560×1440 pixels: the frame's shape, scaled up.
    assert_eq!(body["image_size"], json!({ "width": 1440, "height": 2560 }));
    assert!(body.get("aspect_ratio").is_none(), "{body}");
    let prompt = body["prompt"].as_str().unwrap();
    assert!(prompt.contains("Jembatan tua berkabut"), "{prompt}");
}

#[tokio::test]
async fn character_stills_go_to_seedream_4_5_edit_on_every_fal_image_model() {
    let server = MockServer::start().await;
    let images = images(&server, Some(KEY));

    for model in [
        "fal-ai/flux-2",
        "fal-ai/flux-pro/v1.1",
        "fal-ai/flux-pro/v1.1-ultra",
        "fal-ai/flux/dev",
        "fal-ai/flux/schnell",
    ] {
        let request = with_references(still_request(model));
        assert_eq!(images.quote(&request), Cost::from_cents(4), "{model}");
    }
}

#[tokio::test]
async fn seedream_keeps_at_most_ten_character_references() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(
        &server,
        "fal-ai/bytedance/seedream/v4.5/edit",
        recorded(&server, 200, submitted),
    )
    .await;
    mount_status(&server).await;
    let result = include_str!("recorded/fal/result_ok.json");
    mount_result(&server, recorded(&server, 200, result)).await;
    mount_file(&server).await;
    let mut request = still_request("fal-ai/flux-2");
    request.references = (0..12)
        .map(|n| Media {
            bytes: format!("ref-{n}").into_bytes(),
            extension: "png",
        })
        .collect();

    images(&server, Some(KEY)).generate(&request).await.unwrap();

    let body = submitted_body(&server).await;
    let urls = body["image_urls"].as_array().unwrap();
    assert_eq!(urls.len(), 10);
    // The prompt names Characters in order, so the first ten are kept.
    assert_eq!(urls[0], "data:image/png;base64,cmVmLTA=");
}

#[tokio::test]
async fn the_price_of_a_still_is_known_before_it_is_made() {
    let server = MockServer::start().await;
    let images = images(&server, Some(KEY));

    assert_eq!(
        images.quote(&still_request("fal-ai/flux-pro/v1.1")),
        Cost::from_cents(8)
    );
    // FLUX.1 Schnell: $0.003 per megapixel.
    assert_eq!(
        images.quote(&still_request("fal-ai/flux/schnell")),
        Cost::from_micros(6_000)
    );
    // FLUX.2 [dev]: $0.012 per megapixel.
    assert_eq!(
        images.quote(&still_request("fal-ai/flux-2")),
        Cost::from_micros(24_000)
    );
}

#[tokio::test]
async fn a_refused_key_is_fatal_and_never_repeated() {
    let server = MockServer::start().await;
    let unauthorized = include_str!("recorded/fal/unauthorized.json");
    mount_submit(
        &server,
        "fal-ai/flux/dev",
        recorded(&server, 401, unauthorized),
    )
    .await;

    let error = images(&server, Some(KEY))
        .generate(&still_request("fal-ai/flux/dev"))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("401"), "{error:?}");
    assert!(error.message.contains("Invalid API key"), "{error:?}");
    assert!(!error.message.contains(KEY));
}

#[tokio::test]
async fn an_exhausted_balance_or_a_locked_user_is_out_of_credit() {
    for body in [
        include_str!("recorded/fal/exhausted_balance.json"),
        include_str!("recorded/fal/user_locked.json"),
    ] {
        let server = MockServer::start().await;
        mount_submit(&server, "fal-ai/flux/dev", recorded(&server, 403, body)).await;

        let error = images(&server, Some(KEY))
            .generate(&still_request("fal-ai/flux/dev"))
            .await
            .unwrap_err();

        assert_eq!(error.out_of_credit, Some(Provider::Fal), "{error:?}");
        assert_eq!(
            error.account,
            Some(ProviderAccountId::from(ACCOUNT)),
            "the account whose key the call used"
        );
        assert!(!error.retryable, "{error:?}");
        assert!(error.message.contains("403 Forbidden"), "{error:?}");
        assert!(error.message.contains("Exhausted balance"), "{error:?}");
    }
}

#[tokio::test]
async fn other_refusals_and_outages_are_not_out_of_credit() {
    for (status, body, retryable) in [
        (403, include_str!("recorded/fal/forbidden.json"), false),
        (401, include_str!("recorded/fal/unauthorized.json"), false),
        (429, include_str!("recorded/fal/rate_limited.json"), true),
        (503, "upstream connect error", true),
    ] {
        let server = MockServer::start().await;
        mount_submit(&server, "fal-ai/flux/dev", recorded(&server, status, body)).await;

        let error = images(&server, Some(KEY))
            .generate(&still_request("fal-ai/flux/dev"))
            .await
            .unwrap_err();

        assert_eq!(error.out_of_credit, None, "{error:?}");
        assert_eq!(error.retryable, retryable, "{error:?}");
    }
}

#[tokio::test]
async fn a_rate_limit_is_retryable() {
    let server = MockServer::start().await;
    let limited = include_str!("recorded/fal/rate_limited.json");
    mount_submit(&server, "fal-ai/flux/dev", recorded(&server, 429, limited)).await;

    let error = images(&server, Some(KEY))
        .generate(&still_request("fal-ai/flux/dev"))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn a_job_the_model_refuses_is_fatal() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(
        &server,
        "fal-ai/flux/dev",
        recorded(&server, 200, submitted),
    )
    .await;
    mount_status(&server).await;
    let invalid = include_str!("recorded/fal/validation_error.json");
    mount_result(&server, recorded(&server, 422, invalid)).await;

    let error = images(&server, Some(KEY))
        .generate(&still_request("fal-ai/flux/dev"))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("422"), "{error:?}");
}

#[tokio::test]
async fn a_still_flagged_by_the_safety_checker_is_fatal() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(
        &server,
        "fal-ai/flux/dev",
        recorded(&server, 200, submitted),
    )
    .await;
    mount_status(&server).await;
    let flagged = include_str!("recorded/fal/result_nsfw.json");
    mount_result(&server, recorded(&server, 200, flagged)).await;

    let error = images(&server, Some(KEY))
        .generate(&still_request("fal-ai/flux/dev"))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
}

#[tokio::test]
async fn a_job_still_running_at_the_deadline_is_retryable() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json");
    mount_submit(
        &server,
        "fal-ai/flux/dev",
        recorded(&server, 200, submitted),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(format!("{REQUEST}/status")))
        .respond_with(recorded(
            &server,
            200,
            include_str!("recorded/fal/status_in_progress.json"),
        ))
        .mount(&server)
        .await;
    let images = FalImages::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(Some(KEY))),
    )
    .with_polling(Duration::from_millis(5), Duration::from_millis(60));

    let error = images
        .generate(&still_request("fal-ai/flux/dev"))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn polling_urls_outside_the_fal_queue_are_refused() {
    let server = MockServer::start().await;
    let submitted = include_str!("recorded/fal/queue_submitted.json")
        .replace("{{base}}", "https://elsewhere.example");
    mount_submit(
        &server,
        "fal-ai/flux/dev",
        ResponseTemplate::new(200).set_body_raw(submitted, "application/json"),
    )
    .await;

    let error = images(&server, Some(KEY))
        .generate(&still_request("fal-ai/flux/dev"))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
}

#[tokio::test]
async fn without_a_fal_key_nothing_is_sent() {
    let server = MockServer::start().await;

    let error = images(&server, None)
        .generate(&still_request("fal-ai/flux/dev"))
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(server.received_requests().await.unwrap().is_empty());
}
