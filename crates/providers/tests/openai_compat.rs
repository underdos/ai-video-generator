//! Seam 2: the OpenAI-compatible client behind LLM Custom accounts (spec
//! #64, US 11–12), against a local mock server with recorded responses:
//! the models list, the chat request with a JSON schema, the key header,
//! and the base URL normalising.

use std::time::Duration;

use providers::ProviderError;
use providers::keys::{HttpKeyValidator, KeyValidator, ProviderEndpoints};
use providers::openai_compat::{
    CallError, ChatMessage, ChatRequest, Client, Endpoint, EndpointCheck, EndpointError,
    JsonSchema, normalise_base_url,
};
use serde_json::{Value, json};
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const MODEL: &str = "qwen3-vl-32b";
const KEY: &str = "sk-lokal-7f3e9a1c2b4d6e8f0a1b";

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn endpoint(server: &MockServer, key: Option<&str>) -> Endpoint {
    Endpoint::new(&server.uri(), MODEL, key).unwrap()
}

fn client() -> Client {
    Client::new(Duration::from_secs(5))
}

async fn serve_models(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(recorded(
            200,
            include_str!("recorded/openai_compat/models_ok.json"),
        ))
        .mount(server)
        .await;
}

async fn serve_chat(server: &MockServer, status: u16, body: &str) {
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(recorded(status, body))
        .mount(server)
        .await;
}

async fn requests(server: &MockServer) -> Vec<Request> {
    server.received_requests().await.unwrap_or_default()
}

fn body(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

#[test]
fn base_urls_end_in_v1_without_a_trailing_slash() {
    for (entered, saved) in [
        ("http://10.0.0.5:8000/v1", "http://10.0.0.5:8000/v1"),
        ("http://10.0.0.5:8000/v1/", "http://10.0.0.5:8000/v1"),
        ("http://10.0.0.5:8000", "http://10.0.0.5:8000/v1"),
        ("http://10.0.0.5:8000/", "http://10.0.0.5:8000/v1"),
        (
            "  https://llm.example.org/openai/ ",
            "https://llm.example.org/openai/v1",
        ),
        ("http://localhost:11434", "http://localhost:11434/v1"),
        ("http://127.0.0.1:1234/v1", "http://127.0.0.1:1234/v1"),
        (
            "http://192.168.1.20:8080/api/v1",
            "http://192.168.1.20:8080/api/v1",
        ),
    ] {
        assert_eq!(
            normalise_base_url(entered).as_deref(),
            Some(saved),
            "{entered}"
        );
    }
}

#[test]
fn base_urls_must_be_http_or_https_with_a_host() {
    for entered in [
        "",
        "10.0.0.5:8000",
        "ftp://10.0.0.5/v1",
        "file:///etc/passwd",
        "http://",
        "http://10.0.0.5:8000/v1?x=1",
        "http://10.0.0.5:8000/v1#frag",
        "http://user:pass@10.0.0.5:8000/v1",
    ] {
        assert_eq!(normalise_base_url(entered), None, "{entered}");
    }
}

#[test]
fn an_endpoint_needs_a_base_url_and_a_model_and_drops_an_empty_key() {
    assert_eq!(
        Endpoint::new("nope", MODEL, None),
        Err(EndpointError::BaseUrl)
    );
    assert_eq!(
        Endpoint::new("http://10.0.0.5:8000", "  ", None),
        Err(EndpointError::ModelEmpty)
    );
    let endpoint = Endpoint::new("http://10.0.0.5:8000", " qwen3 ", Some("  ")).unwrap();
    assert_eq!(endpoint.base_url(), "http://10.0.0.5:8000/v1");
    assert_eq!(endpoint.model(), "qwen3");
    assert_eq!(endpoint.api_key(), None);
    let keyed = Endpoint::new("http://10.0.0.5:8000", "qwen3", Some(KEY)).unwrap();
    assert_eq!(keyed.api_key(), Some(KEY));
    assert!(!format!("{keyed:?}").contains(KEY));
}

#[tokio::test]
async fn an_endpoint_is_valid_when_it_lists_the_model_and_answers_in_json() {
    let server = MockServer::start().await;
    serve_models(&server).await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/chat_ok.json"),
    )
    .await;

    let check = client().check(&endpoint(&server, None)).await;

    assert_eq!(check, EndpointCheck::Valid);
    let requests = requests(&server).await;
    assert_eq!(requests.len(), 2);
    assert_eq!(
        (requests[0].method.as_str(), requests[0].url.path()),
        ("GET", "/v1/models")
    );
    assert_eq!(
        (requests[1].method.as_str(), requests[1].url.path()),
        ("POST", "/v1/chat/completions")
    );
    let chat = body(&requests[1]);
    assert_eq!(chat["model"], MODEL);
    assert_eq!(chat["response_format"]["type"], "json_schema");
    let schema = &chat["response_format"]["json_schema"];
    assert!(schema["name"].is_string());
    assert_eq!(schema["schema"]["type"], "object");
    assert_eq!(schema["schema"]["properties"]["ok"]["type"], "boolean");
    assert_eq!(schema["schema"]["required"], json!(["ok"]));
    let max_tokens = chat["max_tokens"].as_u64().unwrap();
    assert!((1..=256).contains(&max_tokens), "{max_tokens}");
    assert!(chat["messages"].as_array().is_some_and(|m| !m.is_empty()));
}

#[tokio::test]
async fn no_authorization_header_is_sent_without_a_key() {
    let server = MockServer::start().await;
    serve_models(&server).await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/chat_ok.json"),
    )
    .await;

    client().check(&endpoint(&server, None)).await;

    let requests = requests(&server).await;
    assert_eq!(requests.len(), 2);
    for request in requests {
        assert!(
            !request.headers.contains_key("authorization"),
            "{}",
            request.url
        );
    }
}

#[tokio::test]
async fn a_key_is_sent_as_a_bearer_token_on_both_calls() {
    let server = MockServer::start().await;
    let bearer = format!("Bearer {KEY}");
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", bearer.as_str()))
        .respond_with(recorded(
            200,
            include_str!("recorded/openai_compat/models_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", bearer.as_str()))
        .respond_with(recorded(
            200,
            include_str!("recorded/openai_compat/chat_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let check = client().check(&endpoint(&server, Some(KEY))).await;

    assert_eq!(check, EndpointCheck::Valid);
}

#[tokio::test]
async fn a_refused_key_is_rejected_without_asking_for_a_chat() {
    for status in [401, 403] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(recorded(
                status,
                include_str!("recorded/openai_compat/unauthorized.json"),
            ))
            .mount(&server)
            .await;

        let check = client().check(&endpoint(&server, Some(KEY))).await;

        let EndpointCheck::Rejected { reason } = check else {
            panic!("{status}: {check:?}");
        };
        assert!(reason.starts_with(&status.to_string()), "{reason}");
        assert!(reason.contains("Unauthorized"), "{reason}");
        assert_eq!(requests(&server).await.len(), 1);
    }
}

#[tokio::test]
async fn a_server_that_cannot_be_reached_is_unreachable() {
    // Nothing listens on port 9.
    let endpoint = Endpoint::new("http://127.0.0.1:9", MODEL, Some(KEY)).unwrap();

    let check = client().check(&endpoint).await;

    let EndpointCheck::Unreachable { reason } = check else {
        panic!("{check:?}");
    };
    assert!(!reason.is_empty());
    assert!(!reason.contains(KEY));
}

#[tokio::test]
async fn a_server_that_does_not_answer_in_time_is_unreachable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            recorded(200, include_str!("recorded/openai_compat/models_ok.json"))
                .set_delay(Duration::from_secs(3)),
        )
        .mount(&server)
        .await;

    let check = Client::new(Duration::from_millis(200))
        .check(&endpoint(&server, None))
        .await;

    assert!(
        matches!(check, EndpointCheck::Unreachable { .. }),
        "{check:?}"
    );
}

#[tokio::test]
async fn a_model_the_server_does_not_list_is_missing_with_the_models_it_has() {
    let server = MockServer::start().await;
    serve_models(&server).await;
    let endpoint = Endpoint::new(&server.uri(), "qwen3-vl-8b", None).unwrap();

    let check = client().check(&endpoint).await;

    assert_eq!(
        check,
        EndpointCheck::ModelMissing {
            model: "qwen3-vl-8b".into(),
            available: vec!["qwen3-vl-32b".into(), "llama-3.1-8b-instruct".into()],
        }
    );
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn an_answer_that_is_not_the_json_asked_for_means_no_json_schema() {
    let server = MockServer::start().await;
    serve_models(&server).await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/chat_rambling.json"),
    )
    .await;

    let check = client().check(&endpoint(&server, None)).await;

    assert!(
        matches!(check, EndpointCheck::NoJsonSchema { .. }),
        "{check:?}"
    );
}

#[tokio::test]
async fn a_server_refusing_response_format_means_no_json_schema() {
    let server = MockServer::start().await;
    serve_models(&server).await;
    serve_chat(
        &server,
        400,
        include_str!("recorded/openai_compat/response_format_unsupported.json"),
    )
    .await;

    let check = client().check(&endpoint(&server, None)).await;

    let EndpointCheck::NoJsonSchema { reason } = check else {
        panic!("{check:?}");
    };
    assert!(reason.contains("json_schema is not supported"), "{reason}");
}

#[tokio::test]
async fn a_chat_sends_the_messages_and_schema_and_reads_the_answer_and_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_partial_json(json!({
            "model": MODEL,
            "messages": [
                {"role": "system", "content": "Kamu penulis cerita."},
                {"role": "user", "content": "Tulis cerita."}
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "story",
                    "strict": true,
                    "schema": {"type": "object"}
                }
            },
            "max_tokens": 4000
        })))
        .respond_with(recorded(
            200,
            include_str!("recorded/openai_compat/chat_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let reply = client()
        .chat(
            &endpoint(&server, None),
            &ChatRequest {
                messages: vec![
                    ChatMessage::system("Kamu penulis cerita."),
                    ChatMessage::user("Tulis cerita."),
                ],
                response_format: Some(JsonSchema::new("story", json!({"type": "object"}))),
                max_tokens: Some(4000),
                temperature: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(reply.content, r#"{"ok": true}"#);
    assert_eq!(reply.json::<Value>().unwrap(), json!({"ok": true}));
    assert_eq!(
        (reply.usage.prompt_tokens, reply.usage.completion_tokens),
        (41, 6)
    );
    assert_eq!(reply.finish_reason.as_deref(), Some("stop"));
}

#[tokio::test]
async fn chat_failures_map_to_provider_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(recorded(
            401,
            include_str!("recorded/openai_compat/unauthorized.json"),
        ))
        .mount(&server)
        .await;
    let request = ChatRequest {
        messages: vec![ChatMessage::user("Halo")],
        response_format: None,
        max_tokens: None,
        temperature: None,
    };

    let rejected = client()
        .chat(&endpoint(&server, Some(KEY)), &request)
        .await
        .unwrap_err();
    assert!(
        matches!(rejected, CallError::Rejected { .. }),
        "{rejected:?}"
    );
    assert!(!ProviderError::from(rejected).retryable);

    let refused = Endpoint::new("http://127.0.0.1:9", MODEL, None).unwrap();
    let unreachable = client().chat(&refused, &request).await.unwrap_err();
    assert!(
        matches!(unreachable, CallError::Unreachable { .. }),
        "{unreachable:?}"
    );
    assert!(ProviderError::from(unreachable).retryable);

    let busy = MockServer::start().await;
    serve_chat(&busy, 503, r#"{"error":{"message":"overloaded"}}"#).await;
    let overloaded = client()
        .chat(&endpoint(&busy, None), &request)
        .await
        .unwrap_err();
    assert!(ProviderError::from(overloaded).retryable);
}

#[tokio::test]
async fn the_key_validator_checks_an_endpoint_with_the_same_calls() {
    let server = MockServer::start().await;
    serve_models(&server).await;
    serve_chat(
        &server,
        200,
        include_str!("recorded/openai_compat/chat_ok.json"),
    )
    .await;
    let validator = HttpKeyValidator::new(ProviderEndpoints::all_at("http://127.0.0.1:9"));

    let check = validator.check_endpoint(&endpoint(&server, None)).await;

    assert_eq!(check, EndpointCheck::Valid);
    assert_eq!(requests(&server).await.len(), 2);
}
