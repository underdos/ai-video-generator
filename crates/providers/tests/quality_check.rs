//! Seam 2: Claude vision as the Quality Check (spec #1, US 74) against a
//! local mock HTTP server serving recorded Messages API responses: request
//! mapping, verdict parsing, cost reporting, and error classification.

use std::sync::Arc;

use base64::Engine as _;
use providers::claude::ClaudeQualityCheck;
use providers::keys::ProviderEndpoints;
use providers::quality::{QualityChecker, QualityRequest, QualitySubject, Verdict};
use providers::{BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};
use wiremock::matchers::{body_partial_json, body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-ant-api03-Qx7rT2vW9yZ1bC3dF5gH7jK9mN1pR3sT5vX7zA9cE1gI3kM5oQ7sU9wY1";

/// The Operator's saved Anthropic key, or none.
struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = (provider == Provider::Anthropic)
            .then_some(self.0)
            .flatten()
            .map(str::to_owned);
        Box::pin(std::future::ready(Ok(key)))
    }
}

fn checker(server: &MockServer, key: Option<&'static str>) -> ClaudeQualityCheck {
    ClaudeQualityCheck::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(key)),
    )
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn frame(byte: u8) -> Media {
    Media {
        bytes: vec![0xFF, 0xD8, byte, byte, 0xFF, 0xD9],
        extension: "jpg",
    }
}

fn motion_clip() -> QualityRequest {
    QualityRequest {
        subject: QualitySubject::MotionClip,
        visual_description: "Spion tengah: kursi penumpang kosong, uang kertas tertinggal.".into(),
        style: "sinematik gelap".into(),
        frames: vec![frame(1), frame(2)],
    }
}

#[tokio::test]
async fn frames_go_to_claude_as_images_with_the_visual_description_and_a_pass_is_priced() {
    let server = MockServer::start().await;
    let encoded = |media: &Media| base64::engine::general_purpose::STANDARD.encode(&media.bytes);
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", KEY))
        .and(body_partial_json(
            serde_json::json!({ "model": "claude-sonnet-5-5" }),
        ))
        .and(body_string_contains(r#""media_type":"image/jpeg""#))
        .and(body_string_contains(encoded(&frame(1))))
        .and(body_string_contains(encoded(&frame(2))))
        .and(body_string_contains("uang kertas tertinggal"))
        .and(body_string_contains("sinematik gelap"))
        .and(body_string_contains(
            r#""required":["passed","summary","defects"]"#,
        ))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/quality_passed.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let billed = checker(&server, Some(KEY))
        .check(&motion_clip())
        .await
        .unwrap();

    assert_eq!(
        billed.value,
        Verdict {
            passed: true,
            summary: "Cocok dengan deskripsi · tanpa cacat".into(),
            defects: Vec::new(),
        }
    );
    assert_eq!(billed.provider, Provider::Anthropic);
    // Sonnet 5.5: 1,500 input tokens at $2/M + 60 output tokens at $10/M.
    assert_eq!(billed.cost, Cost::from_micros(3_000 + 600));
}

#[tokio::test]
async fn a_failed_verdict_lists_each_defect() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/quality_failed.json"),
        ))
        .mount(&server)
        .await;
    let still = QualityRequest {
        subject: QualitySubject::Still,
        frames: vec![frame(3)],
        ..motion_clip()
    };

    let billed = checker(&server, Some(KEY)).check(&still).await.unwrap();

    assert!(!billed.value.passed);
    assert_eq!(
        billed.value.defects,
        vec!["tangan cacat".to_owned(), "teks spion terbalik".to_owned()]
    );
    assert_eq!(billed.cost, Cost::from_micros(8_400 + 800));
}

#[tokio::test]
async fn an_overloaded_api_is_retryable_and_a_rejected_key_or_missing_key_is_fatal() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "sk-ant-wrong"))
        .respond_with(recorded(
            401,
            include_str!("recorded/anthropic/unauthorized.json"),
        ))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", KEY))
        .respond_with(recorded(
            529,
            include_str!("recorded/anthropic/overloaded.json"),
        ))
        .mount(&server)
        .await;

    let overloaded = checker(&server, Some(KEY))
        .check(&motion_clip())
        .await
        .unwrap_err();
    assert!(overloaded.retryable, "{overloaded:?}");

    let rejected = checker(&server, Some("sk-ant-wrong"))
        .check(&motion_clip())
        .await
        .unwrap_err();
    assert!(!rejected.retryable);
    assert!(
        rejected.message.contains("invalid x-api-key"),
        "{rejected:?}"
    );

    let missing = checker(&server, None)
        .check(&motion_clip())
        .await
        .unwrap_err();
    assert!(!missing.retryable, "{missing:?}");
}

#[tokio::test]
async fn a_coded_scene_goes_as_three_frames_with_its_page_errors_and_lint_findings() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/quality_failed.json"),
        ))
        .mount(&server)
        .await;
    let scene = QualityRequest {
        subject: QualitySubject::CodedScene {
            page_errors: vec!["ReferenceError: foo is not defined".into()],
            lint: vec!["baris 12: Math.random dilarang".into()],
        },
        visual_description: "Tiga kristal naik dari lantai gelap".into(),
        style: String::new(),
        frames: vec![frame(1), frame(2), frame(3)],
    };

    let billed = checker(&server, Some(KEY)).check(&scene).await.unwrap();

    assert!(!billed.value.passed);
    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    let content = body["messages"][0]["content"].as_array().unwrap();
    assert_eq!(
        content
            .iter()
            .filter(|block| block["type"] == "image")
            .count(),
        3,
        "the 3 sampled frames"
    );
    let text = content.last().unwrap()["text"].as_str().unwrap();
    for wanted in [
        "Scene Brief: Tiga kristal naik dari lantai gelap",
        "ReferenceError: foo is not defined",
        "Math.random dilarang",
        "25%, 50% and 75%",
    ] {
        assert!(text.contains(wanted), "{wanted} missing from:\n{text}");
    }
    let system = body["system"].as_str().unwrap();
    for wanted in [
        "empty frame",
        "cut off",
        "overlaps",
        "bottom 28%",
        "Scene Brief",
    ] {
        assert!(system.contains(wanted), "{wanted} missing from:\n{system}");
    }
}
