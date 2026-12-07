//! Seam 2: the Quality Check on an LLM Custom account (spec #64, US 14–15),
//! against a local mock OpenAI-compatible server: the still or a Motion
//! Clip's frames as `image_url` parts with the same prompt and verdict
//! schema `ClaudeQualityCheck` sends, the verdict parsed and billed at $0
//! with its tokens, the error mapping, and the image test run before
//! Quality Check moves to LLM Custom.

use std::sync::Arc;

use base64::Engine as _;
use providers::claude::ClaudeQualityCheck;
use providers::keys::{HttpKeyValidator, KeyValidator, ProviderAccountId, ProviderEndpoints};
use providers::openai_compat::{
    Client, CustomLlmAccount, Endpoint, OpenAiCompatQuality, VisionCheck,
};
use providers::quality::{QualityChecker, QualityRequest, QualitySubject, Verdict};
use providers::{BoxFuture, Cost, KeyStore, Media, Provider, ProviderError, Tokens};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const MODEL: &str = "qwen3-vl-32b";
const KEY: &str = "sk-lokal-7f3e9a1c2b4d6e8f0a1b";
const LABEL: &str = "Server rumah";
const ACCOUNT: i64 = 41;

/// The active LLM Custom account at `base_url` (none when `None`), and an
/// Anthropic key for the Claude check the prompt is compared with.
struct Keys {
    base_url: Option<String>,
}

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = (provider == Provider::Anthropic).then(|| "sk-ant-api03-test".to_owned());
        Box::pin(std::future::ready(Ok(key)))
    }

    fn custom_llm(&self) -> BoxFuture<'_, Result<Option<CustomLlmAccount>, ProviderError>> {
        let account = self.base_url.as_deref().map(|base_url| CustomLlmAccount {
            id: ProviderAccountId::from(ACCOUNT),
            label: LABEL.to_owned(),
            endpoint: Endpoint::new(base_url, MODEL, Some(KEY)).unwrap(),
        });
        Box::pin(std::future::ready(Ok(account)))
    }
}

fn checker(server: &MockServer) -> OpenAiCompatQuality {
    OpenAiCompatQuality::new(Arc::new(Keys {
        base_url: Some(server.uri()),
    }))
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

async fn serve_chat(server: &MockServer, status: u16, body: &str) {
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(recorded(status, body))
        .mount(server)
        .await;
}

async fn only_request(server: &MockServer) -> Request {
    let mut requests = server.received_requests().await.unwrap_or_default();
    assert_eq!(requests.len(), 1, "one call");
    requests.remove(0)
}

fn body(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

fn frame(byte: u8) -> Media {
    Media {
        bytes: vec![0xFF, 0xD8, byte, byte, 0xFF, 0xD9],
        extension: "jpg",
    }
}

fn data_url(media: &Media) -> String {
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&media.bytes)
    )
}

fn still() -> QualityRequest {
    QualityRequest {
        subject: QualitySubject::Still,
        visual_description: "Sopir ojol menatap ponsel di atas motor, jembatan gelap.".into(),
        style: "sinematik gelap".into(),
        frames: vec![frame(7)],
    }
}

fn motion_clip() -> QualityRequest {
    QualityRequest {
        subject: QualitySubject::MotionClip,
        visual_description: "Spion tengah: kursi penumpang kosong, uang kertas tertinggal.".into(),
        style: String::new(),
        frames: vec![frame(1), frame(2), frame(3)],
    }
}

/// What Claude's Quality Check sends for the same request: its system
/// prompt, its text prompt and its JSON schema, captured from a mock
/// Anthropic API.
async fn claude_ask(request: &QualityRequest) -> (Value, Value, Value) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(500, r#"{"type":"error"}"#))
        .mount(&server)
        .await;
    let claude = ClaudeQualityCheck::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys { base_url: None }),
    );
    let _ = claude.check(request).await;
    let sent = body(&only_request(&server).await);
    let content = sent["messages"][0]["content"].as_array().unwrap();
    let text = content.last().unwrap()["text"].clone();
    (
        sent["system"].clone(),
        text,
        sent["output_config"]["format"]["schema"].clone(),
    )
}

/// The request matches Claude's for the same visual: the system message,
/// then one user message with each frame as an `image_url` part, in order,
/// and the same text; the verdict schema in `response_format`.
async fn assert_same_ask_as_claude(sent: &Value, request: &QualityRequest) {
    let (system, text, schema) = claude_ask(request).await;
    assert_eq!(sent["model"], MODEL);
    let mut parts: Vec<Value> = request
        .frames
        .iter()
        .map(|frame| json!({"type": "image_url", "image_url": {"url": data_url(frame)}}))
        .collect();
    parts.push(json!({"type": "text", "text": text}));
    assert_eq!(
        sent["messages"],
        json!([
            {"role": "system", "content": system},
            {"role": "user", "content": parts},
        ])
    );
    assert_eq!(
        sent["response_format"],
        json!({
            "type": "json_schema",
            "json_schema": {"name": "verdict", "strict": true, "schema": schema},
        })
    );
}

#[tokio::test]
async fn a_still_goes_as_an_image_part_with_claudes_prompt_and_schema_and_is_billed_at_zero() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/quality_passed.json"),
    )
    .await;

    let billed = checker(&server).check(&still()).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(request.url.path(), "/v1/chat/completions");
    assert_eq!(
        request
            .headers
            .get("authorization")
            .and_then(|value| value.to_str().ok()),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert_same_ask_as_claude(&body(&request), &still()).await;
    assert_eq!(
        billed.value,
        Verdict {
            passed: true,
            summary: "Cocok dengan deskripsi · tanpa cacat".into(),
            defects: Vec::new(),
        }
    );
    assert_eq!(billed.provider, Provider::CustomLlm);
    assert_eq!(billed.cost, Cost::ZERO);
    assert_eq!(billed.estimate, None);
    assert_eq!(
        billed.tokens,
        Some(Tokens {
            prompt: 1214,
            completion: 27,
        })
    );
}

#[tokio::test]
async fn a_motion_clip_sends_every_frame_in_playing_order_and_its_defects_come_back() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/quality_defects.json"),
    )
    .await;

    let billed = checker(&server).check(&motion_clip()).await.unwrap();

    let sent = body(&only_request(&server).await);
    assert_same_ask_as_claude(&sent, &motion_clip()).await;
    let text = sent["messages"][1]["content"][3]["text"].as_str().unwrap();
    assert!(text.contains("The 3 images above are frames"), "{text}");
    assert_eq!(
        billed.value,
        Verdict {
            passed: false,
            summary: "Tangan cacat, teks berantakan".into(),
            defects: vec![
                "tangan kiri enam jari".into(),
                "teks papan nama berantakan".into()
            ],
        }
    );
}

#[tokio::test]
async fn a_model_that_refuses_images_is_fatal_with_its_message() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        400,
        include_str!("recorded/openai_compat/quality_image_refused.json"),
    )
    .await;

    let error = checker(&server).check(&still()).await.unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(
        error.message.starts_with("LLM Custom “Server rumah” "),
        "{error:?}"
    );
    assert!(
        error.message.contains("does not support image input"),
        "the server's own words: {error:?}"
    );
    assert_eq!(error.account, Some(ProviderAccountId::from(ACCOUNT)));
}

#[tokio::test]
async fn an_answer_that_is_not_a_verdict_is_retryable() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/quality_not_a_verdict.json"),
    )
    .await;

    let error = checker(&server).check(&still()).await.unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert_eq!(
        error.message,
        "LLM Custom “Server rumah” menjawab bukan JSON yang valid"
    );
}

#[tokio::test]
async fn a_server_that_refuses_the_connection_is_retryable() {
    let checker = OpenAiCompatQuality::new(Arc::new(Keys {
        base_url: Some("http://127.0.0.1:9".into()),
    }));

    let error = checker.check(&still()).await.unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(
        error
            .message
            .starts_with("LLM Custom “Server rumah” tidak bisa dihubungi: "),
        "{error:?}"
    );
}

#[tokio::test]
async fn without_an_account_the_check_refuses_without_calling() {
    let checker = OpenAiCompatQuality::new(Arc::new(Keys { base_url: None }));

    let error = checker.check(&still()).await.unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("Quality Check"), "{error:?}");
}

fn endpoint(server: &MockServer) -> Endpoint {
    Endpoint::new(&server.uri(), MODEL, None).unwrap()
}

#[tokio::test]
async fn the_image_test_sends_one_small_image_with_the_verdict_prompt_and_passes_on_a_verdict() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/quality_defects.json"),
    )
    .await;

    let check = Client::default().check_vision(&endpoint(&server)).await;

    assert_eq!(check, VisionCheck::Valid, "any verdict will do");
    let sent = body(&only_request(&server).await);
    let parts = sent["messages"][1]["content"].as_array().unwrap();
    assert_eq!(parts.len(), 2, "one image and the prompt: {parts:?}");
    let url = parts[0]["image_url"]["url"].as_str().unwrap();
    assert!(url.starts_with("data:image/jpeg;base64,"), "{url}");
    assert!(url.len() < 2_000, "a small image");
    assert_eq!(sent["response_format"]["json_schema"]["name"], "verdict");
    assert!(parts[1]["text"].as_str().unwrap().contains("Scene's still"));
}

#[tokio::test]
async fn the_image_test_fails_with_the_servers_message_when_images_are_refused() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        400,
        include_str!("recorded/openai_compat/quality_image_refused.json"),
    )
    .await;

    let check = Client::default().check_vision(&endpoint(&server)).await;

    let VisionCheck::Failed { reason } = check else {
        panic!("{check:?}");
    };
    assert!(
        reason.contains("400 Bad Request: This model does not support image input"),
        "{reason}"
    );
}

#[tokio::test]
async fn the_image_test_fails_on_an_answer_that_is_not_a_verdict() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/quality_not_a_verdict.json"),
    )
    .await;

    let check = Client::default().check_vision(&endpoint(&server)).await;

    assert!(matches!(check, VisionCheck::Failed { .. }), "{check:?}");
}

#[tokio::test]
async fn the_key_validator_runs_the_same_image_test() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/quality_passed.json"),
    )
    .await;
    let validator = HttpKeyValidator::new(ProviderEndpoints::all_at("http://127.0.0.1:9"));

    let check = validator.check_vision(&endpoint(&server)).await;

    assert_eq!(check, VisionCheck::Valid);
    assert_eq!(
        only_request(&server).await.url.path(),
        "/v1/chat/completions"
    );
}
