//! Seam 2: the shared Runware client (`providers::runware`) against a local
//! mock HTTP server (spec #64, US 1, 7, 8). Every call is one
//! `POST {base}` with a one-task JSON array and a bearer key; a failed task
//! comes back in `errors[]`.
//!
//! The recorded bodies follow the examples in Runware's docs
//! (`docs/research/rewind-runware.md` §2): no real key was used. The raw
//! `errors[].code` of a 402 is not documented, so `insufficient_balance.json`
//! carries a guessed code; the client goes by the HTTP status alone.

use std::sync::Arc;
use std::time::Duration;

use providers::keys::{BoxFuture, ProviderEndpoints};
use providers::runware::Runware;
use providers::{AccountKey, Cost, KeyStore, Provider, ProviderAccountId, ProviderError};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "rw-test-0123456789abcdefrW9t";

struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        assert_eq!(provider, Provider::Runware);
        Box::pin(std::future::ready(Ok(self.0.map(str::to_owned))))
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn runware(server: &MockServer) -> Runware {
    Runware::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(Some(KEY))),
    )
}

async fn mount(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(response)
        .mount(server)
        .await;
}

fn still_task() -> Value {
    json!({
        "taskType": "imageInference",
        "model": "bytedance:seedream@5.5",
        "positivePrompt": "Jembatan tua berkabut",
        "width": 1080,
        "height": 1920,
    })
}

/// The JSON bodies the client sent, in order.
async fn sent(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

async fn refusal(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    mount(&server, recorded(status, body)).await;
    let client = runware(&server);
    let key = client.key().await.unwrap();
    client
        .run(&key, still_task())
        .await
        .unwrap_err()
        .into_error()
}

#[tokio::test]
async fn a_task_is_sent_alone_with_a_fresh_uuid_and_include_cost_and_its_cost_is_read() {
    let server = MockServer::start().await;
    mount(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/image_inference_ok.json"),
        ),
    )
    .await;
    let client = runware(&server);
    let key = client.key().await.unwrap();

    let first = client.run(&key, still_task()).await.unwrap();
    client.run(&key, still_task()).await.unwrap();

    let bodies = sent(&server).await;
    let tasks: Vec<&Value> = bodies
        .iter()
        .map(|body| {
            let tasks = body.as_array().expect("a JSON array of tasks");
            assert_eq!(tasks.len(), 1, "{body}");
            &tasks[0]
        })
        .collect();
    assert_eq!(tasks[0]["taskType"], "imageInference");
    assert_eq!(tasks[0]["model"], "bytedance:seedream@5.5");
    assert_eq!(tasks[0]["includeCost"], true);
    let uuids: Vec<&str> = tasks
        .iter()
        .map(|task| task["taskUUID"].as_str().unwrap())
        .collect();
    assert!(uuids.iter().all(|uuid| uuid::Uuid::parse_str(uuid).is_ok()));
    assert_ne!(uuids[0], uuids[1], "every task gets a fresh taskUUID");
    assert_eq!(first.task_uuid, uuids[0]);
    assert_eq!(first.cost, Some(Cost::from_micros(36_000)));
    assert_eq!(
        first.data["imageURL"],
        "https://im.runware.ai/image/os/a14d18/ws/2/ii/b7db282d-2943-4f12-992f-77df3ad3ec71.jpg"
    );
}

#[tokio::test]
async fn a_task_that_names_its_uuid_keeps_it() {
    let server = MockServer::start().await;
    mount(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/image_inference_ok.json"),
        ),
    )
    .await;
    let client = runware(&server);
    let key = client.key().await.unwrap();
    let mut task = still_task();
    task["taskUUID"] = json!("39d7207a-87ef-4c93-8082-1431f9c1dc97");

    let result = client.run(&key, task).await.unwrap();

    assert_eq!(result.task_uuid, "39d7207a-87ef-4c93-8082-1431f9c1dc97");
    assert_eq!(
        sent(&server).await[0][0]["taskUUID"],
        "39d7207a-87ef-4c93-8082-1431f9c1dc97"
    );
}

#[tokio::test]
async fn an_answer_without_a_cost_has_none() {
    let server = MockServer::start().await;
    mount(
        &server,
        recorded(
            200,
            r#"{"data":[{"taskType":"imageInference","taskUUID":"39d7207a-87ef-4c93-8082-1431f9c1dc97","imageURL":"https://im.runware.ai/x.jpg"}]}"#,
        ),
    )
    .await;
    let client = runware(&server);
    let key = client.key().await.unwrap();

    let result = client.run(&key, still_task()).await.unwrap();

    assert_eq!(result.cost, None);
}

#[tokio::test]
async fn a_rejected_key_is_fatal() {
    let error = refusal(401, include_str!("recorded/runware/invalid_api_key.json")).await;

    assert!(!error.retryable, "{error:?}");
    assert_eq!(error.out_of_credit, None);
    assert!(
        error.message.starts_with("Runware: 401"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("Invalid API key"),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn a_bad_request_or_a_forbidden_key_is_fatal() {
    for status in [400, 403] {
        let error = refusal(
            status,
            include_str!("recorded/runware/invalid_api_key.json"),
        )
        .await;
        assert!(!error.retryable, "{status}: {error:?}");
        assert_eq!(error.out_of_credit, None, "{status}");
    }
}

#[tokio::test]
async fn an_empty_balance_is_out_of_credit_on_the_account_whose_key_was_used() {
    let server = MockServer::start().await;
    mount(
        &server,
        recorded(
            402,
            include_str!("recorded/runware/insufficient_balance.json"),
        ),
    )
    .await;
    let client = runware(&server);
    let key = AccountKey {
        key: KEY.into(),
        account: Some(ProviderAccountId::from(7)),
    };

    let error = client
        .run(&key, still_task())
        .await
        .unwrap_err()
        .into_error();

    assert!(!error.retryable);
    assert_eq!(error.out_of_credit, Some(Provider::Runware));
    assert_eq!(error.account, Some(ProviderAccountId::from(7)));
    assert!(
        error
            .message
            .contains("Your account balance is insufficient."),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn a_full_model_queue_is_retried_after_the_wait_runware_names() {
    let error = refusal(
        429,
        include_str!("recorded/runware/service_overloaded.json"),
    )
    .await;

    assert!(error.retryable);
    assert_eq!(error.out_of_credit, None);
    assert_eq!(error.retry_after, Some(Duration::from_secs(30)));
}

#[tokio::test]
async fn the_retry_after_header_is_read_when_the_body_names_no_wait() {
    let server = MockServer::start().await;
    mount(
        &server,
        recorded(
            429,
            include_str!("recorded/runware/rate_limit_exceeded.json"),
        )
        .insert_header("Retry-After", "12"),
    )
    .await;
    let client = runware(&server);
    let key = client.key().await.unwrap();

    let error = client
        .run(&key, still_task())
        .await
        .unwrap_err()
        .into_error();

    assert!(error.retryable);
    assert_eq!(error.retry_after, Some(Duration::from_secs(12)));
}

#[tokio::test]
async fn outages_are_retried() {
    for (status, body) in [
        (500, include_str!("recorded/runware/server_error.json")),
        (503, include_str!("recorded/runware/server_error.json")),
        (504, include_str!("recorded/runware/timeout_provider.json")),
    ] {
        let error = refusal(status, body).await;
        assert!(error.retryable, "{status}: {error:?}");
        assert_eq!(error.out_of_credit, None, "{status}");
    }
}

#[tokio::test]
async fn an_upstream_timeout_is_retried_whatever_its_status() {
    let error = refusal(400, include_str!("recorded/runware/timeout_provider.json")).await;

    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn a_request_too_large_for_the_rate_limit_is_not_retried() {
    let error = refusal(
        429,
        r#"{"errors":[{"code":"inferenceRateLimitRequestTooLarge","message":"The request is larger than the rate limit allows."}]}"#,
    )
    .await;

    assert!(!error.retryable, "{error:?}");
}

#[tokio::test]
async fn the_key_is_never_repeated_in_an_error() {
    let body =
        format!(r#"{{"errors":[{{"code":"invalidApiKey","message":"Invalid API key {KEY}"}}]}}"#);
    let error = refusal(401, &body).await;

    assert!(!error.message.contains(KEY), "{}", error.message);
}

#[tokio::test]
async fn without_a_saved_key_nothing_is_sent() {
    let server = MockServer::start().await;
    let client = Runware::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(None)),
    );

    let error = client.key().await.unwrap_err();

    assert!(!error.retryable);
    assert!(sent(&server).await.is_empty());
}
