//! Seam 2: the Writer on an LLM Custom account (spec #64, US 18–20),
//! against a local mock OpenAI-compatible server: the request (messages,
//! `response_format` with the step's JSON schema, model, optional key), the
//! same prompts and schemas `ClaudeWriter` sends, answers parsed and billed
//! at $0 with their tokens, and the error mapping.

use std::sync::Arc;
use std::time::Duration;

use providers::claude::ClaudeWriter;
use providers::keys::{ProviderAccountId, ProviderEndpoints};
use providers::openai_compat::{CustomLlmAccount, Endpoint, OpenAiCompatWriter};
use providers::writer::{
    BeatBrief, FactualClaim, FitBrief, LineDraft, PublishKitBrief, SceneDraft, StoryBrief,
    StoryCheckBrief, StoryDraft, Writer,
};
use providers::{BoxFuture, Cost, KeyStore, Provider, ProviderError, Tokens};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const MODEL: &str = "qwen3-vl-32b";
const KEY: &str = "sk-lokal-7f3e9a1c2b4d6e8f0a1b";
const LABEL: &str = "Server rumah";
const ACCOUNT: i64 = 41;

/// The active LLM Custom account at `base_url` (none when `None`), and an
/// Anthropic key for the Claude writer the prompts are compared with.
struct Keys {
    base_url: Option<String>,
    key: Option<&'static str>,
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
            endpoint: Endpoint::new(base_url, MODEL, self.key).unwrap(),
        });
        Box::pin(std::future::ready(Ok(account)))
    }
}

fn writer_at(base_url: &str, key: Option<&'static str>) -> OpenAiCompatWriter {
    OpenAiCompatWriter::new(Arc::new(Keys {
        base_url: Some(base_url.to_owned()),
        key,
    }))
}

fn writer(server: &MockServer) -> OpenAiCompatWriter {
    writer_at(&server.uri(), Some(KEY))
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

/// What Claude's writer sends for the same step: its system prompt, user
/// prompt and JSON schema, captured from a mock Anthropic API.
async fn claude_ask<T>(
    call: impl AsyncFnOnce(&ClaudeWriter) -> Result<T, ProviderError>,
) -> (Value, Value, Value) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(500, r#"{"type":"error"}"#))
        .mount(&server)
        .await;
    let claude = ClaudeWriter::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys {
            base_url: None,
            key: None,
        }),
    );
    let _ = call(&claude).await;
    let sent = body(&only_request(&server).await);
    (
        sent["system"].clone(),
        sent["messages"][0]["content"].clone(),
        sent["output_config"]["format"]["schema"].clone(),
    )
}

/// The request sent to the LLM Custom server matches Claude's for the same
/// step: system message, user message, and schema under `name`.
fn assert_same_ask(sent: &Value, claude: (Value, Value, Value), name: &str) {
    let (system, prompt, schema) = claude;
    assert_eq!(sent["model"], MODEL);
    assert_eq!(
        sent["messages"],
        json!([
            {"role": "system", "content": system},
            {"role": "user", "content": prompt},
        ])
    );
    assert_eq!(
        sent["response_format"],
        json!({
            "type": "json_schema",
            "json_schema": {"name": name, "strict": true, "schema": schema},
        })
    );
}

fn brief() -> StoryBrief {
    let beat = |name: &str| BeatBrief {
        name: name.into(),
        description: format!("{name} beat"),
        optional: false,
    };
    StoryBrief {
        idea: "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        language: "id".into(),
        duration_seconds: 30,
        word_budget: 75,
        beats: vec![beat("Hook"), beat("Build"), beat("Payoff")],
        avoid: vec!["politik".into()],
        characters: Vec::new(),
        sound_effects: false,
        revision: None,
    }
}

/// The Story in `recorded/openai_compat/writer_story_ok.json`.
fn recorded_story() -> StoryDraft {
    let line = |speaker: Option<&str>, text: &str, delivery: Option<&str>| LineDraft {
        character: speaker.map(str::to_owned),
        text: text.into(),
        delivery: delivery.map(str::to_owned),
    };
    let scene = |beat: &str, title: &str, visual: &str, lines| SceneDraft {
        beat: Some(beat.into()),
        title: title.into(),
        visual_description: visual.into(),
        lines,
        sound_effects: Vec::new(),
    };
    StoryDraft {
        title: "Penunggu Jembatan Ancol".into(),
        mood: "mencekam".into(),
        scenes: vec![
            scene(
                "Hook",
                "Order jam sembilan",
                "Sopir ojol menatap layar ponsel di atas motor, jembatan gelap di belakangnya.",
                vec![line(
                    None,
                    "Setiap malam jam sembilan, order yang sama masuk.",
                    Some("Pelan, berbisik"),
                )],
            ),
            scene(
                "Build",
                "Penumpang diam",
                "Seorang perempuan berbaju putih berdiri di ujung jembatan berkabut.",
                vec![
                    line(Some("Raka"), "Mbak, sesuai aplikasi ya?", Some("Ragu")),
                    line(None, "Perempuan itu tidak menjawab.", None),
                ],
            ),
            scene(
                "Payoff",
                "Spion kosong",
                "Spion motor memantulkan jok belakang yang kosong.",
                vec![line(
                    None,
                    "Di spion, jok belakang kosong.",
                    Some("Tegang, berhenti sejenak"),
                )],
            ),
        ],
    }
}

#[tokio::test]
async fn a_story_is_asked_with_claudes_prompts_and_schema_and_billed_at_zero_with_its_tokens() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/writer_story_ok.json"),
    )
    .await;

    let billed = writer(&server).write_story(&brief()).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(request.url.path(), "/v1/chat/completions");
    assert_eq!(
        request
            .headers
            .get("authorization")
            .and_then(|value| value.to_str().ok()),
        Some(format!("Bearer {KEY}").as_str())
    );
    let claude = claude_ask(async |claude| claude.write_story(&brief()).await).await;
    assert_same_ask(&body(&request), claude, "story");

    assert_eq!(billed.value, recorded_story());
    assert_eq!(billed.provider, Provider::CustomLlm);
    assert_eq!(billed.cost, Cost::ZERO);
    assert_eq!(billed.estimate, None);
    assert_eq!(
        billed.tokens,
        Some(Tokens {
            prompt: 1830,
            completion: 412,
        })
    );
}

#[tokio::test]
async fn an_account_without_a_key_sends_no_authorization_header() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/writer_story_ok.json"),
    )
    .await;

    writer_at(&server.uri(), None)
        .write_story(&brief())
        .await
        .unwrap();

    let request = only_request(&server).await;
    assert!(request.headers.get("authorization").is_none());
}

#[tokio::test]
async fn the_story_check_uses_claudes_prompt_and_schema() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/writer_check_ok.json"),
    )
    .await;
    let check = StoryCheckBrief {
        language: "id".into(),
        story: recorded_story(),
        avoid: vec!["politik".into()],
        evidence: vec!["Jembatan Ancol ramai dibahas di TikTok".into()],
    };

    let billed = writer(&server).check_story(&check).await.unwrap();

    let claude = claude_ask(async |claude| claude.check_story(&check).await).await;
    assert_same_ask(&body(&only_request(&server).await), claude, "story_check");
    assert_eq!(
        billed.value.rule_violations,
        vec!["Scene 2 menyebut merek aplikasi ojol yang nyata.".to_owned()]
    );
    assert_eq!(
        billed.value.factual_claims,
        vec![FactualClaim {
            claim: "Jembatan Ancol dibangun tahun 1970.".into(),
            supported: false,
        }]
    );
    assert_eq!(
        (billed.provider, billed.cost),
        (Provider::CustomLlm, Cost::ZERO)
    );
    assert_eq!(
        billed.tokens,
        Some(Tokens {
            prompt: 980,
            completion: 64,
        })
    );
}

#[tokio::test]
async fn a_duration_fit_uses_claudes_prompt_and_the_storys_own_beats() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/writer_story_ok.json"),
    )
    .await;
    let fit = FitBrief {
        story: recorded_story(),
        language: "id".into(),
        duration_seconds: 15,
        voiced_ms: 18_400,
        word_target: 30,
    };

    let billed = writer(&server).fit_story(&fit).await.unwrap();

    let sent = body(&only_request(&server).await);
    let claude = claude_ask(async |claude| claude.fit_story(&fit).await).await;
    assert_same_ask(&sent, claude, "story");
    assert_eq!(
        sent["response_format"]["json_schema"]["schema"]["properties"]["scenes"]["items"]["properties"]
            ["beat"]["enum"],
        json!(["Hook", "Build", "Payoff"])
    );
    assert_eq!(billed.value, recorded_story());
}

#[tokio::test]
async fn the_publish_kit_uses_claudes_prompt_and_schema() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/writer_publish_kit_ok.json"),
    )
    .await;
    let kit = PublishKitBrief {
        idea: "Penunggu Jembatan Ancol".into(),
        story_title: "Penunggu Jembatan Ancol".into(),
        language: "id".into(),
        transcript: "Malam itu, jembatan Ancol sepi.".into(),
    };

    let billed = writer(&server).write_publish_kit(&kit).await.unwrap();

    let claude = claude_ask(async |claude| claude.write_publish_kit(&kit).await).await;
    assert_same_ask(&body(&only_request(&server).await), claude, "publish_kit");
    assert_eq!(billed.value.title, "Penumpang Misterius Jembatan Ancol");
    assert_eq!(billed.value.hashtags, vec!["horor", "urban legend", "ojol"]);
    assert_eq!(
        billed.tokens,
        Some(Tokens {
            prompt: 402,
            completion: 58,
        })
    );
}

async fn story_failure(server: &MockServer) -> ProviderError {
    writer(server)
        .write_story(&brief())
        .await
        .expect_err("the call fails")
}

const NOT_JSON: &str = "LLM Custom “Server rumah” menjawab bukan JSON yang valid";

#[tokio::test]
async fn an_answer_that_is_not_json_is_retryable() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/chat_rambling.json"),
    )
    .await;

    let error = story_failure(&server).await;

    assert!(error.retryable, "{error:?}");
    assert_eq!(error.message, NOT_JSON);
    assert_eq!(error.usage_limit_until, None, "never a Claude usage limit");
    assert_eq!(error.account, Some(ProviderAccountId::from(ACCOUNT)));
}

#[tokio::test]
async fn an_answer_that_does_not_match_the_schema_is_retryable() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/writer_story_mismatch.json"),
    )
    .await;

    let error = story_failure(&server).await;

    assert!(error.retryable, "{error:?}");
    assert_eq!(error.message, NOT_JSON);
}

#[tokio::test]
async fn a_server_that_refuses_the_connection_is_retryable() {
    let error = writer_at("http://127.0.0.1:9", None)
        .write_story(&brief())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(
        error
            .message
            .starts_with("LLM Custom “Server rumah” tidak bisa dihubungi: "),
        "{error:?}"
    );
    assert!(
        error.message.len() > "LLM Custom “Server rumah” tidak bisa dihubungi: ".len(),
        "with the reason: {error:?}"
    );
}

#[tokio::test]
async fn a_server_that_does_not_answer_in_time_is_retryable() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            recorded(
                200,
                include_str!("recorded/openai_compat/writer_story_ok.json"),
            )
            .set_delay(Duration::from_secs(5)),
        )
        .mount(&server)
        .await;

    let error = writer(&server)
        .with_timeout(Duration::from_millis(200))
        .write_story(&brief())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(
        error
            .message
            .starts_with("LLM Custom “Server rumah” tidak bisa dihubungi: waktu habis"),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_refused_key_is_fatal_without_the_key_in_the_message() {
    let server = MockServer::start().await;
    serve_chat(
        &server,
        401,
        include_str!("recorded/openai_compat/unauthorized.json"),
    )
    .await;

    let error = story_failure(&server).await;

    assert!(!error.retryable, "{error:?}");
    assert!(
        error.message.starts_with("LLM Custom “Server rumah” "),
        "{error:?}"
    );
    assert!(!error.message.contains(KEY));
    assert_eq!(error.account, Some(ProviderAccountId::from(ACCOUNT)));
}

#[tokio::test]
async fn an_overloaded_server_is_retryable() {
    let server = MockServer::start().await;
    serve_chat(&server, 503, r#"{"error":{"message":"overloaded"}}"#).await;

    let error = story_failure(&server).await;

    assert!(error.retryable, "{error:?}");
    assert!(
        error.message.starts_with("LLM Custom “Server rumah” "),
        "{error:?}"
    );
}

#[tokio::test]
async fn without_an_account_the_writer_refuses_without_calling() {
    let writer = OpenAiCompatWriter::new(Arc::new(Keys {
        base_url: None,
        key: None,
    }));

    let error = writer.write_story(&brief()).await.unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("LLM Custom"), "{error:?}");
}
