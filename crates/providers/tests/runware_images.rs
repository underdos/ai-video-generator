//! Seam 2: the Runware image adapter (Seedream 5.5 and Seedream 5.0 Flash)
//! against a local mock HTTP server (spec #64, US 4, 5, 7). One
//! `imageInference` task per still at the frame size; a Character still
//! goes to the same model with its Character References as
//! `inputs.referenceImages`. The ledger gets the `cost` Runware reports, or
//! the list price when it reports none.
//!
//! The recorded bodies follow the response schema in each model's
//! `schema.json` (runware.ai/docs/models/<id>/schema.json, read
//! 2026-12-07); no real key was used.

use std::sync::Arc;
use std::time::Duration;

use providers::image::{ImageGenerator, ImageRequest, RunwareImages};
use providers::keys::{BoxFuture, ProviderEndpoints};
use providers::{AccountKey, Cost, KeyStore, Media, Provider, ProviderAccountId, ProviderError};
use serde_json::{Value, json};
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "rw-test-0123456789abcdefrW9t";
const SEEDREAM_5_5: &str = "bytedance:seedream@5.5";
const SEEDREAM_5_0_FLASH: &str = "bytedance:seedream@5.0-flash";
/// What the recorded `imageBase64Data` decodes to: a JPEG.
const STILL: &[u8] = b"\xff\xd8\xff\xe0seedream-5.5-still";

struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        assert_eq!(provider, Provider::Runware);
        Box::pin(std::future::ready(Ok(self.0.map(str::to_owned))))
    }
}

/// A key store whose active Runware account is account 7.
struct AccountSeven;

impl KeyStore for AccountSeven {
    fn api_key(&self, _provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        Box::pin(std::future::ready(Ok(Some(KEY.to_owned()))))
    }

    fn account_key(
        &self,
        _provider: Provider,
    ) -> BoxFuture<'_, Result<Option<AccountKey>, ProviderError>> {
        Box::pin(std::future::ready(Ok(Some(AccountKey {
            key: KEY.into(),
            account: Some(ProviderAccountId::from(7)),
        }))))
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn images(server: &MockServer) -> RunwareImages {
    RunwareImages::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(Some(KEY))),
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

fn reference(n: usize) -> Media {
    Media {
        bytes: format!("ref-{n}").into_bytes(),
        extension: "png",
    }
}

fn character_request(model: &str, references: usize) -> ImageRequest {
    ImageRequest {
        references: (0..references).map(reference).collect(),
        ..still_request(model)
    }
}

/// Answers every inference task with `response`.
async fn mount_inference(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .and(body_partial_json(json!([{ "taskType": "imageInference" }])))
        .respond_with(response)
        .mount(server)
        .await;
}

/// The tasks the adapter sent, in order.
async fn sent_tasks(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.method.as_str() == "POST")
        .map(|request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let tasks = body.as_array().expect("a JSON array of tasks");
            assert_eq!(tasks.len(), 1, "one task per request: {body}");
            tasks[0].clone()
        })
        .collect()
}

/// `task` without its fresh `taskUUID`, which no test can predict.
fn without_uuid(mut task: Value) -> Value {
    let uuid = task
        .as_object_mut()
        .unwrap()
        .remove("taskUUID")
        .expect("a taskUUID");
    assert!(uuid::Uuid::parse_str(uuid.as_str().unwrap()).is_ok());
    task
}

#[tokio::test]
async fn a_still_is_one_image_inference_task_at_the_frame_size_charged_at_runwares_cost() {
    let server = MockServer::start().await;
    mount_inference(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/image_inference_base64.json"),
        ),
    )
    .await;

    let billed = images(&server)
        .generate(&still_request(SEEDREAM_5_5))
        .await
        .unwrap();

    let tasks = sent_tasks(&server).await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(
        without_uuid(tasks[0].clone()),
        json!({
            "taskType": "imageInference",
            "model": "bytedance:seedream@5.5",
            "positivePrompt": "Jembatan tua berkabut, lampu merah berkedip\n\n\
                               Style: cinematic film still, low-key lighting",
            "width": 1080,
            "height": 1920,
            "outputType": "base64Data",
            "deliveryMethod": "sync",
            "numberResults": 1,
            "includeCost": true,
        })
    );
    assert_eq!(billed.value.bytes, STILL);
    assert_eq!(billed.value.extension, "jpg");
    assert_eq!(billed.provider, Provider::Runware);
    assert_eq!(billed.cost, Cost::from_micros(36_000), "Runware's own cost");
}

#[tokio::test]
async fn a_character_still_goes_to_the_same_model_with_its_references_in_order() {
    let server = MockServer::start().await;
    mount_inference(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/image_inference_base64.json"),
        ),
    )
    .await;

    images(&server)
        .generate(&character_request(SEEDREAM_5_0_FLASH, 2))
        .await
        .unwrap();

    let task = &sent_tasks(&server).await[0];
    assert_eq!(task["model"], "bytedance:seedream@5.0-flash");
    assert_eq!(task["width"], 1080);
    assert_eq!(task["height"], 1920);
    assert_eq!(
        task["inputs"],
        json!({
            "referenceImages": [
                "data:image/png;base64,cmVmLTA=",
                "data:image/png;base64,cmVmLTE=",
            ],
        })
    );
}

#[tokio::test]
async fn more_than_ten_references_are_cut_to_the_first_ten() {
    let server = MockServer::start().await;
    mount_inference(
        &server,
        recorded(
            200,
            r#"{"data":[{"taskType":"imageInference","taskUUID":"39d7207a-87ef-4c93-8082-1431f9c1dc97","imageBase64Data":"/9j/4HNlZWRyZWFtLTUuNS1zdGlsbA=="}]}"#,
        ),
    )
    .await;
    let client = images(&server);
    let request = character_request(SEEDREAM_5_5, 12);

    let billed = client.generate(&request).await.unwrap();

    let task = &sent_tasks(&server).await[0];
    let references = task["inputs"]["referenceImages"].as_array().unwrap();
    assert_eq!(references.len(), 10);
    assert_eq!(references[0], "data:image/png;base64,cmVmLTA=");
    assert_eq!(references[9], "data:image/png;base64,cmVmLTk=");
    // No cost in the answer: the list price of what was sent, $0.02 plus
    // $0.008 for each of the 10 references.
    assert_eq!(billed.cost, Cost::from_micros(100_000));
    assert_eq!(client.quote(&request), Cost::from_micros(100_000));
}

#[tokio::test]
async fn without_a_cost_in_the_answer_the_list_price_is_charged() {
    let no_cost = r#"{"data":[{"taskType":"imageInference","taskUUID":"39d7207a-87ef-4c93-8082-1431f9c1dc97","imageBase64Data":"/9j/4HNlZWRyZWFtLTUuNS1zdGlsbA=="}]}"#;
    for (request, price) in [
        // Seedream 5.5: $0.02 a still up to 2.61 MP, $0.008 a reference.
        (still_request(SEEDREAM_5_5), Cost::from_micros(20_000)),
        (
            character_request(SEEDREAM_5_5, 2),
            Cost::from_micros(36_000),
        ),
        // Seedream 5.0 Flash: $0.01926 a still, references free.
        (still_request(SEEDREAM_5_0_FLASH), Cost::from_micros(19_260)),
        (
            character_request(SEEDREAM_5_0_FLASH, 3),
            Cost::from_micros(19_260),
        ),
    ] {
        let server = MockServer::start().await;
        mount_inference(&server, recorded(200, no_cost)).await;
        let client = images(&server);

        let billed = client.generate(&request).await.unwrap();

        assert_eq!(billed.cost, price, "{request:?}");
        assert_eq!(client.quote(&request), price, "{request:?}");
    }
}

#[tokio::test]
async fn an_image_url_in_the_answer_is_downloaded() {
    let server = MockServer::start().await;
    let body = include_str!("recorded/runware/image_inference_ok.json")
        .replace("https://im.runware.ai", &server.uri());
    mount_inference(&server, recorded(200, &body)).await;
    Mock::given(method("GET"))
        .and(path(
            "/image/os/a14d18/ws/2/ii/b7db282d-2943-4f12-992f-77df3ad3ec71.jpg",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(STILL))
        .expect(1)
        .mount(&server)
        .await;

    let billed = images(&server)
        .generate(&still_request(SEEDREAM_5_5))
        .await
        .unwrap();

    assert_eq!(billed.value.bytes, STILL);
    assert_eq!(billed.value.extension, "jpg");
    assert_eq!(billed.cost, Cost::from_micros(36_000));
    let download = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.method.as_str() == "GET")
        .unwrap();
    assert!(
        !download.headers.contains_key("authorization"),
        "the key goes only to the API"
    );
}

#[tokio::test]
async fn a_still_past_runwares_sync_wait_is_polled_by_its_task_uuid_never_sent_again() {
    let server = MockServer::start().await;
    mount_inference(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/image_inference_processing.json"),
        ),
    )
    .await;
    Mock::given(method("POST"))
        .and(path("/"))
        .and(body_partial_json(json!([{ "taskType": "getResponse" }])))
        .respond_with(recorded(
            200,
            include_str!("recorded/runware/image_inference_processing.json"),
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/"))
        .and(body_partial_json(json!([{ "taskType": "getResponse" }])))
        .respond_with(recorded(
            200,
            include_str!("recorded/runware/get_response_image_ok.json"),
        ))
        .mount(&server)
        .await;

    let billed = images(&server)
        .with_polling(Duration::from_millis(10), Duration::from_secs(5))
        .generate(&still_request(SEEDREAM_5_5))
        .await
        .unwrap();

    let tasks = sent_tasks(&server).await;
    let inference: Vec<&Value> = tasks
        .iter()
        .filter(|task| task["taskType"] == "imageInference")
        .collect();
    assert_eq!(inference.len(), 1, "the still is paid for once");
    let polls: Vec<&Value> = tasks
        .iter()
        .filter(|task| task["taskType"] == "getResponse")
        .collect();
    assert_eq!(polls.len(), 2);
    for poll in polls {
        assert_eq!(poll["taskUUID"], inference[0]["taskUUID"]);
        assert_eq!(
            poll.as_object().unwrap().len(),
            2,
            "getResponse takes only taskType and taskUUID: {poll}"
        );
    }
    assert_eq!(billed.value.bytes, STILL);
    assert_eq!(billed.cost, Cost::from_micros(20_000));
}

/// Answers every `getResponse` with `response`.
async fn mount_poll(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/"))
        .and(body_partial_json(json!([{ "taskType": "getResponse" }])))
        .respond_with(response)
        .mount(server)
        .await;
}

/// The tasks of `task_type` among `tasks`.
fn of_type<'a>(tasks: &'a [Value], task_type: &str) -> Vec<&'a Value> {
    tasks
        .iter()
        .filter(|task| task["taskType"] == task_type)
        .collect()
}

#[tokio::test]
async fn a_still_whose_connection_drops_is_polled_not_sent_again() {
    let server = MockServer::start().await;
    // The still arrives, but its answer never does.
    mount_inference(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/image_inference_base64.json"),
        )
        .set_delay(Duration::from_secs(3)),
    )
    .await;
    mount_poll(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/get_response_image_ok.json"),
        ),
    )
    .await;
    let client = RunwareImages::with_timeout(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(Some(KEY))),
        Duration::from_millis(300),
    )
    .with_polling(Duration::from_millis(10), Duration::from_secs(5));
    let request = still_request(SEEDREAM_5_5);

    // The step retries a failed attempt; neither attempt sends it again.
    let billed = match client.generate(&request).await {
        Ok(billed) => billed,
        Err(_) => client.generate(&request).await.unwrap(),
    };

    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "imageInference");
    assert_eq!(submits.len(), 1, "exactly one submit: a second bills twice");
    let polls = of_type(&tasks, "getResponse");
    assert!(!polls.is_empty());
    for poll in polls {
        assert_eq!(poll["taskUUID"], submits[0]["taskUUID"]);
    }
    assert_eq!(billed.value.bytes, STILL);
}

#[tokio::test]
async fn a_still_refused_by_a_server_error_is_looked_up_on_the_retry_under_the_same_task_uuid() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .and(body_partial_json(json!([{ "taskType": "imageInference" }])))
        .respond_with(recorded(
            503,
            include_str!("recorded/runware/server_error.json"),
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mount_poll(
        &server,
        recorded(400, include_str!("recorded/runware/task_not_found.json")),
    )
    .await;
    mount_inference(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/image_inference_base64.json"),
        ),
    )
    .await;
    let client = images(&server).with_polling(Duration::from_millis(10), Duration::from_secs(5));
    let request = still_request(SEEDREAM_5_5);

    let error = client.generate(&request).await.unwrap_err();
    assert!(error.retryable, "{error:?}");
    let billed = client.generate(&request).await.unwrap();

    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "imageInference");
    assert_eq!(submits.len(), 2);
    assert_eq!(
        submits[0], submits[1],
        "the same task and taskUUID: Runware refuses it if the first arrived"
    );
    assert_eq!(billed.value.bytes, STILL);
}

#[tokio::test]
async fn an_empty_balance_is_out_of_credit_on_the_account_whose_key_was_used() {
    let server = MockServer::start().await;
    mount_inference(
        &server,
        recorded(
            402,
            include_str!("recorded/runware/insufficient_balance.json"),
        ),
    )
    .await;
    let client = RunwareImages::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(AccountSeven),
    );

    let error = client
        .generate(&still_request(SEEDREAM_5_5))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert_eq!(error.out_of_credit, Some(Provider::Runware));
    assert_eq!(error.account, Some(ProviderAccountId::from(7)));
}

#[tokio::test]
async fn a_full_model_queue_is_retried_after_the_wait_runware_names() {
    let server = MockServer::start().await;
    mount_inference(
        &server,
        recorded(
            429,
            include_str!("recorded/runware/service_overloaded.json"),
        ),
    )
    .await;

    let error = images(&server)
        .generate(&still_request(SEEDREAM_5_5))
        .await
        .unwrap_err();

    assert!(error.retryable);
    assert_eq!(error.retry_after, Some(Duration::from_secs(30)));
}

#[tokio::test]
async fn a_model_runware_does_not_offer_here_is_refused_before_calling() {
    let server = MockServer::start().await;

    let error = images(&server)
        .generate(&still_request("bytedance:seedream@4.5"))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn without_a_saved_runware_account_nothing_is_sent() {
    let server = MockServer::start().await;
    let client = RunwareImages::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(None)),
    );

    let error = client
        .generate(&still_request(SEEDREAM_5_5))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert!(error.message.contains("Runware"), "{}", error.message);
    assert!(server.received_requests().await.unwrap().is_empty());
}
