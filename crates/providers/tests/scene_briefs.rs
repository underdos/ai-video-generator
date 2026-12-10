//! Seam 2: the Scene Briefs of a coded Production (spec #75, US 14–19) on
//! Claude's API (mock server) and on LLM Custom (mock OpenAI-compatible
//! server). Both get the same prompt and schema (ADR-0008: the Scene Briefs
//! are writing, so they follow Penulisan), and both parse the same answer.
//! The CLI backend is covered in `claude_cli.rs`.

use std::sync::Arc;

use providers::claude::ClaudeWriter;
use providers::keys::{ProviderAccountId, ProviderEndpoints};
use providers::openai_compat::{CustomLlmAccount, Endpoint, OpenAiCompatModel};
use providers::writer::{
    BriefAsset, BriefPart, BriefScene, SceneBriefDraft, SceneBriefsBrief, Writer,
};
use providers::{BoxFuture, Cost, KeyStore, Provider, ProviderError, Tokens};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const MODEL: &str = "qwen3-vl-32b";

/// An Anthropic key, and the active LLM Custom account at `base_url`.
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
            endpoint: Endpoint::new(base_url, MODEL, None).unwrap(),
        });
        Box::pin(std::future::ready(Ok(account)))
    }
}

fn claude(server: &MockServer) -> ClaudeWriter {
    ClaudeWriter::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys { base_url: None }),
    )
}

fn custom(server: &MockServer) -> OpenAiCompatModel {
    OpenAiCompatModel::new(Arc::new(Keys {
        base_url: Some(server.uri()),
    }))
}

fn recorded(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json")
}

async fn serve(server: &MockServer, route: &str, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path(route))
        .respond_with(response)
        .mount(server)
        .await;
}

async fn only_request(server: &MockServer) -> Value {
    let requests = server.received_requests().await.unwrap_or_default();
    assert_eq!(requests.len(), 1, "one call");
    let request: &Request = &requests[0];
    serde_json::from_slice(&request.body).unwrap()
}

fn brief() -> SceneBriefsBrief {
    SceneBriefsBrief {
        idea: "Jembatan yang runtuh tiga kali di malam yang sama".into(),
        story_title: "Jembatan yang Tak Pernah Selesai".into(),
        language: "id".into(),
        avoid: vec![],
        scenes: vec![
            BriefScene {
                title: "Jembatan kosong".into(),
                visual_description: "Jembatan beton setengah jadi di tengah kabut pagi.".into(),
                duration_ms: 9_400,
                lines: vec![(None, "Jembatan ini dibangun tiga kali.".into())],
            },
            BriefScene {
                title: "Pak Darmo".into(),
                visual_description: "Pak Darmo berdiri di ujung jembatan.".into(),
                duration_ms: 8_000,
                lines: vec![(Some("Pak Darmo".into()), "Saya tahu sebabnya.".into())],
            },
        ],
        look: "Palet: latar #0b1020, utama #7c5cff. Font Inter.".into(),
        assets: vec![BriefAsset {
            name: "logo.svg".into(),
            kind: "logo".into(),
            description: "Logo kanal".into(),
        }],
        cameras: ["orbit", "push", "pull", "rise", "drift", "still"]
            .map(str::to_owned)
            .to_vec(),
        parts: ["particles", "shapes", "rings", "figure"]
            .map(|name| BriefPart {
                name: name.to_owned(),
                description: format!("{name} dari Scene Kit"),
            })
            .to_vec(),
        max_blocks: 6,
        max_words: 6,
    }
}

fn recorded_briefs() -> Vec<SceneBriefDraft> {
    vec![
        SceneBriefDraft {
            idea: "Jembatan beton setengah jadi muncul dari kabut; kamera mendekat pelan.".into(),
            blocks: vec!["JEMBATAN INI".into(), "RUNTUH TIGA KALI".into()],
            camera: "push".into(),
            parts: vec!["shapes".into(), "particles".into()],
            character: None,
        },
        SceneBriefDraft {
            idea: "Sosok Pak Darmo berdiri di ujung jembatan, cincin cahaya berputar di \
                   sekelilingnya."
                .into(),
            blocks: vec!["PAK DARMO TAHU".into()],
            camera: "orbit".into(),
            parts: vec!["figure".into(), "rings".into()],
            character: Some("Pak Darmo".into()),
        },
    ]
}

#[tokio::test]
async fn claude_on_the_api_writes_all_the_briefs_in_one_sonnet_call() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/v1/messages",
        recorded(include_str!("recorded/anthropic/scene_briefs_ok.json")),
    )
    .await;

    let billed = claude(&server).write_scene_briefs(&brief()).await.unwrap();

    assert_eq!(billed.value, recorded_briefs());
    // 1500 input tokens at $2/M and 900 output tokens at $10/M.
    assert_eq!(billed.provider, Provider::Anthropic);
    assert_eq!(billed.cost, Cost::from_micros(3_000 + 9_000));
    let sent = only_request(&server).await;
    assert_eq!(sent["model"], "claude-sonnet-5-5");
    assert_eq!(sent["output_config"]["effort"], "medium");
    let schema = &sent["output_config"]["format"]["schema"];
    assert_eq!(
        schema["properties"]["briefs"]["items"]["properties"]["camera"]["enum"],
        json!(["orbit", "push", "pull", "rise", "drift", "still"])
    );
    let prompt = sent["messages"][0]["content"].as_str().unwrap();
    assert!(
        prompt.contains("Scene 1: Jembatan kosong (9.4 seconds)"),
        "{prompt}"
    );
    assert!(prompt.contains("Bahasa Indonesia"), "{prompt}");
}

#[tokio::test]
async fn llm_custom_gets_claudes_prompt_and_schema_and_is_charged_nothing() {
    let claude_server = MockServer::start().await;
    serve(
        &claude_server,
        "/v1/messages",
        ResponseTemplate::new(500).set_body_raw(r#"{"type":"error"}"#, "application/json"),
    )
    .await;
    let _ = claude(&claude_server).write_scene_briefs(&brief()).await;
    let asked = only_request(&claude_server).await;
    let server = MockServer::start().await;
    serve(
        &server,
        "/v1/chat/completions",
        recorded(include_str!(
            "recorded/openai_compat/writer_scene_briefs_ok.json"
        )),
    )
    .await;

    let billed = custom(&server).write_scene_briefs(&brief()).await.unwrap();

    assert_eq!(billed.value, recorded_briefs());
    assert_eq!(billed.provider, Provider::CustomLlm);
    assert_eq!(billed.cost, Cost::ZERO);
    assert_eq!(
        billed.tokens,
        Some(Tokens {
            prompt: 1_320,
            completion: 780,
        })
    );
    let sent = only_request(&server).await;
    assert_eq!(
        sent["messages"],
        json!([
            {"role": "system", "content": asked["system"]},
            {"role": "user", "content": asked["messages"][0]["content"]},
        ])
    );
    assert_eq!(
        sent["response_format"]["json_schema"]["schema"],
        asked["output_config"]["format"]["schema"]
    );
    assert_eq!(
        sent["response_format"]["json_schema"]["name"],
        "scene_briefs"
    );
}

#[tokio::test]
async fn an_answer_with_a_missing_brief_or_a_long_block_is_retryable_on_both() {
    let spoilt = |change: fn(&mut Value)| {
        let mut briefs: Value = json!({ "briefs": [
            { "idea": "a", "blocks": ["satu"], "camera": "push", "parts": [], "character": "" },
            { "idea": "b", "blocks": ["dua"], "camera": "orbit", "parts": [], "character": "" },
        ]});
        change(&mut briefs);
        briefs.to_string()
    };
    let one_missing: fn(&mut Value) = |briefs| {
        briefs["briefs"].as_array_mut().unwrap().pop();
    };
    let long_block: fn(&mut Value) = |briefs| {
        briefs["briefs"][0]["blocks"] = json!(["satu dua tiga empat lima enam tujuh"]);
    };
    for change in [one_missing, long_block] {
        let text = spoilt(change);
        let claude_server = MockServer::start().await;
        let message = json!({
            "model": "claude-sonnet-5-5", "type": "message", "role": "assistant",
            "content": [{ "type": "text", "text": text }], "stop_reason": "end_turn",
            "usage": { "input_tokens": 10, "output_tokens": 10 },
        });
        serve(
            &claude_server,
            "/v1/messages",
            recorded(&message.to_string()),
        )
        .await;
        let error = claude(&claude_server)
            .write_scene_briefs(&brief())
            .await
            .unwrap_err();
        assert!(error.retryable, "{error}");

        let custom_server = MockServer::start().await;
        let chat = json!({
            "choices": [{ "message": { "role": "assistant", "content": text },
                          "finish_reason": "stop" }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 10 },
        });
        serve(
            &custom_server,
            "/v1/chat/completions",
            recorded(&chat.to_string()),
        )
        .await;
        let error = custom(&custom_server)
            .write_scene_briefs(&brief())
            .await
            .unwrap_err();
        assert!(error.retryable, "{error}");
    }
}
