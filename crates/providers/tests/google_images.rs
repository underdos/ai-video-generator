//! Seam 2: the Google Gemini image adapter (Nano Banana 2) against a local
//! mock HTTP server (spec #54, US 9–11, 14). One `POST /v1beta/interactions`
//! per still; the image comes back inline in the `model_output` step.
//!
//! Google's docs give no verbatim response body, only the path the SDKs
//! read (`steps[].type == "model_output"`, `content[].type == "image"`,
//! base64 `data`), so the recorded bodies follow that path. Error bodies
//! follow the documented `{"error": {"code", "message"}}`.

use std::sync::Arc;

use base64::Engine as _;
use providers::image::{GoogleImages, ImageGenerator, ImageRequest};
use providers::keys::{BoxFuture, ProviderEndpoints};
use providers::{AccountKey, Cost, KeyStore, Media, Provider, ProviderAccountId, ProviderError};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "AIzaSyD-test-0123456789abcdefXk2Q";
const INTERACTIONS: &str = "/v1beta/interactions";
/// What the recorded `model_output` image block decodes to.
const STILL: &[u8] = b"\x89PNG\r\n\x1a\nnano-banana-still";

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

fn images(server: &MockServer, key: Option<&'static str>) -> GoogleImages {
    GoogleImages::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(key)),
    )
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

fn reference(name: &str) -> Media {
    Media {
        bytes: format!("reference of {name}").into_bytes(),
        extension: "png",
    }
}

fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

async fn mount_interaction(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path(INTERACTIONS))
        .and(header("x-goog-api-key", KEY))
        // Pins the documented request and response shape.
        .and(header("api-revision", "2026-05-20"))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

/// The JSON body of the one interaction the adapter sent.
async fn sent_body(server: &MockServer) -> Value {
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1, "one interaction per still");
    serde_json::from_slice(&requests[0].body).unwrap()
}

#[tokio::test]
async fn a_still_at_1k_is_one_interaction_with_the_styled_prompt_in_9_16() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_image_ok.json"),
        ),
    )
    .await;

    let billed = images(&server, Some(KEY))
        .generate(&still_request("gemini-3.1-flash-image@1K"))
        .await
        .unwrap();

    assert_eq!(
        sent_body(&server).await,
        json!({
            "model": "gemini-3.1-flash-image",
            "input": [{
                "type": "text",
                "text": "Jembatan tua berkabut, lampu merah berkedip\n\n\
                         Style: cinematic film still, low-key lighting",
            }],
            "response_format": {"type": "image", "aspect_ratio": "9:16", "image_size": "1K"},
        })
    );
    // The image of the model_output step, not the thought's draft.
    assert_eq!(billed.value.bytes, STILL);
    assert_eq!(billed.value.extension, "png");
    assert_eq!(billed.provider, Provider::Google);
    assert_eq!(billed.cost, Cost::from_micros(67_000));
}

#[tokio::test]
async fn the_hemat_variant_asks_for_0_5k_and_costs_less() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_image_ok.json"),
        ),
    )
    .await;
    let adapter = images(&server, Some(KEY));
    let request = still_request("gemini-3.1-flash-image@0.5K");

    let quoted = adapter.quote(&request);
    let billed = adapter.generate(&request).await.unwrap();

    assert_eq!(
        sent_body(&server).await["response_format"],
        json!({"type": "image", "aspect_ratio": "9:16", "image_size": "512"})
    );
    assert_eq!(billed.cost, Cost::from_micros(45_000));
    assert_eq!(quoted, billed.cost);
}

#[tokio::test]
async fn a_horizontal_niche_asks_for_16_9() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_image_ok.json"),
        ),
    )
    .await;

    images(&server, Some(KEY))
        .generate(&ImageRequest {
            width: 1920,
            height: 1080,
            ..still_request("gemini-3.1-flash-image@1K")
        })
        .await
        .unwrap();

    assert_eq!(
        sent_body(&server).await["response_format"]["aspect_ratio"],
        "16:9"
    );
}

#[tokio::test]
async fn character_references_follow_the_prompt_as_image_parts_in_order_at_most_four() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_image_ok.json"),
        ),
    )
    .await;
    let names = ["Mbah Sarmi", "Pak Darto", "Rina", "Bayu", "Sekar"];
    let adapter = images(&server, Some(KEY));
    let request = ImageRequest {
        references: names.iter().map(|name| reference(name)).collect(),
        ..still_request("gemini-3.1-flash-image@1K")
    };

    let billed = adapter.generate(&request).await.unwrap();

    let body = sent_body(&server).await;
    assert_eq!(body["model"], "gemini-3.1-flash-image", "the same model");
    let input = body["input"].as_array().unwrap();
    assert_eq!(input[0]["type"], "text");
    let parts: Vec<Value> = input[1..].to_vec();
    let expected: Vec<Value> = names[..4]
        .iter()
        .map(|name| {
            json!({
                "type": "image",
                "mime_type": "image/png",
                "data": base64(format!("reference of {name}").as_bytes()),
            })
        })
        .collect();
    assert_eq!(parts, expected, "the first four, in the prompt's order");
    // A Character still costs what a plain still of its size costs.
    assert_eq!(billed.cost, Cost::from_micros(67_000));
    assert_eq!(adapter.quote(&request), Cost::from_micros(67_000));
}

#[tokio::test]
async fn a_jpeg_reference_is_sent_as_image_jpeg() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_image_ok.json"),
        ),
    )
    .await;

    images(&server, Some(KEY))
        .generate(&ImageRequest {
            references: vec![Media {
                bytes: b"jpeg reference".to_vec(),
                extension: "jpg",
            }],
            ..still_request("gemini-3.1-flash-image@1K")
        })
        .await
        .unwrap();

    assert_eq!(
        sent_body(&server).await["input"][1]["mime_type"],
        "image/jpeg"
    );
}

/// The refusal of an interaction answered with `status` and `body`.
async fn refusal(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    mount_interaction(&server, recorded(status, body)).await;
    images(&server, Some(KEY))
        .generate(&still_request("gemini-3.1-flash-image@1K"))
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_depleted_prepay_balance_is_out_of_credit_and_not_retried() {
    let error = refusal(402, include_str!("recorded/google/payment_required.json")).await;

    assert!(!error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
    assert_eq!(
        error.message,
        "Google Gemini: 402 Payment Required: Your Prepay credit balance is depleted."
    );
}

#[tokio::test]
async fn a_spend_cap_is_out_of_credit_and_not_retried() {
    let error = refusal(429, include_str!("recorded/google/spend_cap.json")).await;

    assert!(!error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
    assert_eq!(
        error.message,
        "Google Gemini: 429 Too Many Requests: Your project has exceeded its spend cap."
    );
}

#[tokio::test]
async fn a_spend_cap_in_googles_standard_error_format_is_out_of_credit() {
    let error = refusal(
        429,
        include_str!("recorded/google/resource_exhausted_spend_cap.json"),
    )
    .await;

    assert!(!error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
}

/// The upgrade hint appended to a Free Tier refusal (spec #64, US 22).
const UPGRADE_HINT: &str =
    " Upgrade tier Google di https://ai.dev/rate-limit (perlu billing aktif).";

/// The hint after a message that already names Google's upgrade page.
const SHORT_UPGRADE_HINT: &str = " Upgrade tier Google (perlu billing aktif).";

#[tokio::test]
async fn a_free_tier_refusal_is_out_of_credit_with_the_upgrade_hint_naming_googles_page_once() {
    // Recorded in production, 2026-12-07: the Free Tier has 0 quota for
    // every image and video model.
    let error = refusal(429, include_str!("recorded/google/free_tier.json")).await;

    assert!(!error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
    assert_eq!(
        error.message,
        format!(
            "Google Gemini: 429 Too Many Requests: Rate limit exceeded for model \
             gemini-3.1-flash-image (limit: 0 requests per day on Free Tier). \
             Please upgrade your tier at https://ai.dev/rate-limit{SHORT_UPGRADE_HINT}"
        )
    );
    assert_eq!(
        error.message.matches("https://ai.dev/rate-limit").count(),
        1
    );
}

#[tokio::test]
async fn a_free_tier_or_zero_limit_message_in_any_case_is_out_of_credit() {
    for message in [
        "Quota exceeded: FREE TIER requests per day.",
        "Rate limit exceeded (LIMIT: 0 requests per minute).",
    ] {
        let body =
            json!({"error": {"code": 429, "message": message, "status": "RESOURCE_EXHAUSTED"}});
        let error = refusal(429, &body.to_string()).await;

        assert!(!error.retryable, "{message}: {error:?}");
        assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
        assert!(error.message.ends_with(UPGRADE_HINT), "{error:?}");
    }
}

#[tokio::test]
async fn a_spend_cap_gets_no_upgrade_hint() {
    let error = refusal(429, include_str!("recorded/google/spend_cap.json")).await;

    assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
    assert!(!error.message.contains("Upgrade tier"), "{error:?}");
}

#[tokio::test]
async fn a_resource_exhausted_rate_limit_is_retried_not_out_of_credit() {
    // Google's standard error format reports every 429, rate limits
    // included, as RESOURCE_EXHAUSTED.
    let error = refusal(
        429,
        include_str!("recorded/google/resource_exhausted_rate_limit.json"),
    )
    .await;

    assert!(error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, None, "{error:?}");
}

#[tokio::test]
async fn an_out_of_credit_refusal_names_the_account_whose_key_was_used() {
    struct AccountKeys;
    impl KeyStore for AccountKeys {
        fn api_key(
            &self,
            _provider: Provider,
        ) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
            unreachable!("the adapter reads the key with its account")
        }
        fn account_key(
            &self,
            provider: Provider,
        ) -> BoxFuture<'_, Result<Option<AccountKey>, ProviderError>> {
            assert_eq!(provider, Provider::Google);
            Box::pin(std::future::ready(Ok(Some(AccountKey {
                key: KEY.into(),
                account: Some(ProviderAccountId::from(7)),
            }))))
        }
    }
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(402, include_str!("recorded/google/payment_required.json")),
    )
    .await;

    let error = GoogleImages::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(AccountKeys),
    )
    .generate(&still_request("gemini-3.1-flash-image@1K"))
    .await
    .unwrap_err();

    assert_eq!(error.out_of_credit, Some(Provider::Google), "{error:?}");
    assert_eq!(error.account, Some(ProviderAccountId::from(7)));
}

#[tokio::test]
async fn a_per_minute_rate_limit_is_retried() {
    let error = refusal(429, include_str!("recorded/google/rate_limited.json")).await;

    assert!(error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, None, "{error:?}");
}

#[tokio::test]
async fn a_daily_quota_is_retried_later() {
    let error = refusal(429, include_str!("recorded/google/quota_exceeded.json")).await;

    assert!(error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, None, "{error:?}");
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
async fn an_outage_is_retried() {
    let error = refusal(503, include_str!("recorded/google/unavailable.json")).await;

    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn an_answer_without_an_image_is_retried() {
    let server = MockServer::start().await;
    mount_interaction(
        &server,
        recorded(
            200,
            include_str!("recorded/google/interaction_text_only.json"),
        ),
    )
    .await;

    let error = images(&server, Some(KEY))
        .generate(&still_request("gemini-3.1-flash-image@1K"))
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(error.message.contains("no image"), "{error:?}");
}

#[tokio::test]
async fn the_key_is_never_repeated_in_an_error() {
    let body = format!(r#"{{"error": {{"code": "invalid_request", "message": "bad key {KEY}"}}}}"#);

    let error = refusal(400, &body).await;

    assert!(!error.retryable);
    assert!(!error.message.contains(KEY), "{error:?}");
}

#[tokio::test]
async fn without_a_saved_key_nothing_is_sent() {
    let server = MockServer::start().await;

    let error = images(&server, None)
        .generate(&still_request("gemini-3.1-flash-image@1K"))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert_eq!(error.message, "no Google Gemini API key is saved");
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_model_or_size_is_refused_without_a_call() {
    let server = MockServer::start().await;
    let adapter = images(&server, Some(KEY));

    for model in [
        "gemini-3.1-flash-image@4k",
        "gemini-3.1-flash-image@2K",
        "gemini-4-hydrogen@1K",
    ] {
        let error = adapter.generate(&still_request(model)).await.unwrap_err();

        assert!(!error.retryable, "{model}: {error:?}");
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn list_prices_follow_googles_table() {
    use providers::image::list_price;

    assert_eq!(
        list_price("google:gemini-3.1-flash-image@1K", 1080, 1920, 0),
        Some(Cost::from_micros(67_000))
    );
    assert_eq!(
        list_price("google:gemini-3.1-flash-image@1K", 1080, 1920, 3),
        Some(Cost::from_micros(67_000))
    );
    assert_eq!(
        list_price("google:gemini-3.1-flash-image@0.5K", 1080, 1920, 1),
        Some(Cost::from_micros(45_000))
    );
}
