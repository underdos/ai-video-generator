//! Seam 2: Coded Scene code (spec #75, ticket #84) on Claude's API (mock
//! server). The CLI is covered in `claude_cli.rs`. Scene code is Claude
//! only (ADR-0008): LLM Custom refuses it.

use std::sync::Arc;

use providers::claude::ClaudeWriter;
use providers::keys::{ProviderAccountId, ProviderEndpoints};
use providers::openai_compat::{CustomLlmAccount, Endpoint, OpenAiCompatModel};
use providers::writer::{BriefAsset, SceneCodeBrief, SceneCodeFix, SceneFeedback, Writer};
use providers::{BoxFuture, Cost, KeyStore, Provider, ProviderError};
use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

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
            id: ProviderAccountId::from(7),
            label: "Server rumah".to_owned(),
            endpoint: Endpoint::new(base_url, "qwen3-vl-32b", None).unwrap(),
        });
        Box::pin(std::future::ready(Ok(account)))
    }
}

fn brief() -> SceneCodeBrief {
    SceneCodeBrief {
        idea: "Tiga kristal naik dari lantai gelap dan menyatu".into(),
        blocks: vec!["JEMBATAN INI".into()],
        camera: "push".into(),
        parts: vec!["shapes".into()],
        character: None,
        language: "id".into(),
        duration_seconds: 9.4,
        width: 1080,
        height: 1920,
        look: "Palet: latar #0b1020. Font Inter.".into(),
        style_module: "export const look = {};".into(),
        kit_reference: "# Scene Kit".into(),
        assets: vec![BriefAsset {
            name: "logo.svg".into(),
            kind: "logo".into(),
            description: "Logo kanal".into(),
        }],
    }
}

fn recorded() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(
        include_str!("recorded/anthropic/scene_code_ok.json"),
        "application/json",
    )
}

async fn serve(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(response)
        .mount(server)
        .await;
}

fn claude(server: &MockServer) -> ClaudeWriter {
    ClaudeWriter::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys { base_url: None }),
    )
}

async fn sent(server: &MockServer) -> Value {
    let requests = server.received_requests().await.unwrap_or_default();
    assert_eq!(requests.len(), 1, "one call");
    serde_json::from_slice(&requests[0].body).unwrap()
}

#[tokio::test]
async fn claude_on_the_api_writes_a_scene_in_one_sonnet_call() {
    let server = MockServer::start().await;
    serve(&server, recorded()).await;

    let billed = claude(&server).write_scene_code(&brief()).await.unwrap();

    assert!(billed.value.html.contains("window.seek"));
    assert_eq!(billed.provider, Provider::Anthropic);
    // 3200 input tokens at $2/M and 5400 output tokens at $10/M.
    assert_eq!(billed.cost, Cost::from_micros(6_400 + 54_000));
    let request = sent(&server).await;
    assert_eq!(request["model"], "claude-sonnet-5-5");
    assert_eq!(request["output_config"]["effort"], "medium");
    assert_eq!(
        request["output_config"]["format"]["schema"]["required"],
        serde_json::json!(["html", "notes"])
    );
    let system = request["system"].as_str().unwrap();
    assert!(system.contains("window.seek"), "{system}");
    assert!(system.contains("# Scene Kit"), "{system}");
    let prompt = request["messages"][0]["content"].as_str().unwrap();
    assert!(prompt.contains("Tiga kristal naik"), "{prompt}");
}

#[tokio::test]
async fn a_fix_on_the_api_carries_the_html_and_the_verdict() {
    let server = MockServer::start().await;
    serve(&server, recorded()).await;
    let fix = SceneCodeFix {
        brief: brief(),
        html: "<html>CURRENT-HTML-MARK</html>".into(),
        feedback: SceneFeedback::Defects(vec!["Quality Check: bingkai kosong".into()]),
    };

    claude(&server).fix_scene_code(&fix).await.unwrap();

    let request = sent(&server).await;
    let prompt = request["messages"][0]["content"].as_str().unwrap();
    assert!(prompt.contains("CURRENT-HTML-MARK"), "{prompt}");
    assert!(prompt.contains("bingkai kosong"), "{prompt}");
}

#[tokio::test]
async fn a_scene_answer_without_html_is_retryable() {
    let server = MockServer::start().await;
    serve(
        &server,
        ResponseTemplate::new(200).set_body_raw(
            r#"{"model":"claude-sonnet-5-5","content":[{"type":"text","text":"{\"notes\":\"x\"}"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}}"#,
            "application/json",
        ),
    )
    .await;

    let error = claude(&server)
        .write_scene_code(&brief())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error}");
}

#[tokio::test]
async fn llm_custom_does_not_write_scene_code() {
    let server = MockServer::start().await;
    let model = OpenAiCompatModel::new(Arc::new(Keys {
        base_url: Some(server.uri()),
    }));

    let error = model.write_scene_code(&brief()).await.unwrap_err();

    assert!(!error.retryable, "{error}");
    assert!(error.message.contains("Claude"), "{error}");
    assert!(server.received_requests().await.unwrap().is_empty());
}
