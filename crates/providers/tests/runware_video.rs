//! Seam 2: the Runware video adapter (Seedance 1.0 Pro Fast at 720p and
//! Kling 2.5 Turbo Standard) against a local mock HTTP server (spec #64,
//! US 6, 7, 9). One async `videoInference` task per Motion Clip, polled
//! with `getResponse` by its `taskUUID`; a clip is never sent twice under
//! two `taskUUID`s, so it is never billed twice.
//!
//! The recorded bodies follow each model's `schema.json` and the task
//! polling page (runware.ai/docs, read 2026-12-07); no real key was used.

use std::sync::Arc;
use std::time::Duration;

use providers::keys::{BoxFuture, ProviderEndpoints};
use providers::video::{RunwareVideo, VideoGenerator, VideoRequest};
use providers::{AccountKey, Cost, KeyStore, Media, Provider, ProviderAccountId, ProviderError};
use serde_json::{Value, json};
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "rw-test-0123456789abcdefrW9t";
const SEEDANCE: &str = "bytedance:2@2";
const KLING: &str = "klingai:6@0";
const CLIP: &[u8] = b"\x00\x00\x00\x18ftypmp42runware-clip";
const VIDEO_PATH: &str = "/video/os/a14d18/ws/2/vi/b7db282d-2943-4f12-992f-77df3ad3ec71.mp4";

/// A key store whose active Runware account is account 7.
struct AccountSeven;

impl KeyStore for AccountSeven {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        assert_eq!(provider, Provider::Runware);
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

struct NoKey;

impl KeyStore for NoKey {
    fn api_key(&self, _provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

/// The finished clip's answer, its `videoURL` on the mock server.
fn finished(server: &MockServer) -> ResponseTemplate {
    recorded(
        200,
        &include_str!("recorded/runware/get_response_video_ok.json")
            .replace("{server}", &server.uri()),
    )
}

/// Polls every 10 ms and gives an attempt 5 s.
fn video(server: &MockServer) -> RunwareVideo {
    RunwareVideo::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(AccountSeven),
    )
    .with_polling(Duration::from_millis(10), Duration::from_secs(5))
}

fn first_frame() -> Media {
    Media {
        bytes: b"scene-3-still".to_vec(),
        extension: "png",
    }
}

fn clip_request(model: &str, duration: Duration) -> VideoRequest {
    VideoRequest {
        prompt: "Kabut turun pelan di atas jembatan tua".into(),
        style: "cinematic film still, low-key lighting".into(),
        model: model.into(),
        image: first_frame(),
        duration,
        width: 1080,
        height: 1920,
    }
}

async fn mount_submit(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .and(body_partial_json(json!([{ "taskType": "videoInference" }])))
        .respond_with(response)
        .mount(server)
        .await;
}

/// Answers the first `times` polls with `response` (every poll when
/// `None`); mount the earlier answers first.
async fn mount_poll(server: &MockServer, response: ResponseTemplate, times: Option<u64>) {
    let mock = Mock::given(method("POST"))
        .and(path("/"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .and(body_partial_json(json!([{ "taskType": "getResponse" }])))
        .respond_with(response);
    let mock = match times {
        Some(times) => mock.up_to_n_times(times),
        None => mock,
    };
    mock.mount(server).await;
}

async fn mount_download(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path(VIDEO_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_raw(CLIP.to_vec(), "video/mp4"))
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

fn of_type<'a>(tasks: &'a [Value], task_type: &str) -> Vec<&'a Value> {
    tasks
        .iter()
        .filter(|task| task["taskType"] == task_type)
        .collect()
}

#[tokio::test]
async fn a_motion_clip_is_submitted_async_polled_by_its_task_uuid_and_downloaded() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        ),
    )
    .await;
    mount_poll(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/get_response_video_processing.json"),
        ),
        Some(2),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;

    let billed = video(&server)
        .generate(&clip_request(SEEDANCE, Duration::from_millis(4_300)))
        .await
        .unwrap();

    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "videoInference");
    assert_eq!(submits.len(), 1);
    let mut submit = submits[0].clone();
    let task_uuid = submit.as_object_mut().unwrap().remove("taskUUID").unwrap();
    assert!(uuid::Uuid::parse_str(task_uuid.as_str().unwrap()).is_ok());
    assert_eq!(
        submit,
        json!({
            "taskType": "videoInference",
            "model": "bytedance:2@2",
            "positivePrompt": "Kabut turun pelan di atas jembatan tua\n\nStyle: cinematic film still, low-key lighting",
            "inputs": { "frameImages": ["data:image/png;base64,c2NlbmUtMy1zdGlsbA=="] },
            "duration": 5,
            "width": 704,
            "height": 1248,
            "deliveryMethod": "async",
            "outputType": "URL",
            "outputFormat": "MP4",
            "numberResults": 1,
            "includeCost": true,
        })
    );
    let polls = of_type(&tasks, "getResponse");
    assert_eq!(polls.len(), 3, "two while processing, then the result");
    for poll in polls {
        assert_eq!(
            *poll,
            json!({ "taskType": "getResponse", "taskUUID": task_uuid })
        );
    }
    let download = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.method.as_str() == "GET")
        .expect("the clip is downloaded");
    assert!(
        download.headers.get("authorization").is_none(),
        "the key goes only to the API"
    );
    assert_eq!(billed.value.bytes, CLIP);
    assert_eq!(billed.value.extension, "mp4");
    assert_eq!(billed.provider, Provider::Runware);
    assert_eq!(billed.cost, Cost::from_micros(102_950), "Runware's cost");
}

#[tokio::test]
async fn seedance_asks_for_the_scene_rounded_up_within_1_2_to_12_seconds() {
    let adapter = RunwareVideo::new(
        &ProviderEndpoints::all_at("http://127.0.0.1:9"),
        Arc::new(NoKey),
    );
    let quote = |seconds: f64| adapter.quote(SEEDANCE, Duration::from_secs_f64(seconds));

    // $0.02059 per second asked for.
    assert_eq!(quote(5.0), Cost::from_micros(102_950));
    assert_eq!(quote(4.3), Cost::from_micros(102_950), "rounded up to 5 s");
    assert_eq!(quote(0.6), Cost::from_micros(24_708), "at least 1.2 s");
    assert_eq!(quote(30.0), Cost::from_micros(247_080), "at most 12 s");
    assert_eq!(adapter.longest_clip(SEEDANCE), Duration::from_secs(12));

    for (seconds, asked) in [(0.6, json!(1.2)), (7.2, json!(8)), (30.0, json!(12))] {
        let server = MockServer::start().await;
        mount_submit(
            &server,
            recorded(
                200,
                include_str!("recorded/runware/video_inference_async.json"),
            ),
        )
        .await;
        mount_poll(&server, finished(&server), None).await;
        mount_download(&server).await;
        video(&server)
            .generate(&clip_request(SEEDANCE, Duration::from_secs_f64(seconds)))
            .await
            .unwrap();
        let tasks = sent_tasks(&server).await;
        assert_eq!(
            of_type(&tasks, "videoInference")[0]["duration"],
            asked,
            "{seconds} s"
        );
    }
}

#[tokio::test]
async fn kling_makes_5_or_10_second_clips_and_longer_scenes_take_10() {
    let adapter = RunwareVideo::new(
        &ProviderEndpoints::all_at("http://127.0.0.1:9"),
        Arc::new(NoKey),
    );
    let quote = |seconds: u64| adapter.quote(KLING, Duration::from_secs(seconds));

    // $0.042 per second.
    assert_eq!(quote(3), Cost::from_micros(210_000));
    assert_eq!(quote(5), Cost::from_micros(210_000));
    assert_eq!(quote(6), Cost::from_micros(420_000));
    assert_eq!(
        quote(14),
        Cost::from_micros(420_000),
        "the Compositor trims it"
    );
    assert_eq!(adapter.longest_clip(KLING), Duration::from_secs(10));

    for (seconds, asked) in [(3, 5), (7, 10), (14, 10)] {
        let server = MockServer::start().await;
        mount_submit(
            &server,
            recorded(
                200,
                include_str!("recorded/runware/video_inference_async.json"),
            ),
        )
        .await;
        mount_poll(&server, finished(&server), None).await;
        mount_download(&server).await;
        video(&server)
            .generate(&clip_request(KLING, Duration::from_secs(seconds)))
            .await
            .unwrap();
        let tasks = sent_tasks(&server).await;
        let submit = of_type(&tasks, "videoInference")[0];
        assert_eq!(submit["model"], "klingai:6@0");
        assert_eq!(submit["duration"], json!(asked), "{seconds} s");
        assert!(
            submit.get("width").is_none(),
            "Kling takes no size: {submit}"
        );
    }
}

#[tokio::test]
async fn a_submit_whose_connection_drops_is_polled_not_sent_again() {
    let server = MockServer::start().await;
    // The submit arrives, but its answer never does.
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        )
        .set_delay(Duration::from_secs(3)),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;
    let adapter = RunwareVideo::with_timeout(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(AccountSeven),
        Duration::from_millis(300),
    )
    .with_polling(Duration::from_millis(10), Duration::from_secs(5));

    let billed = adapter
        .generate(&clip_request(SEEDANCE, Duration::from_secs(5)))
        .await
        .unwrap();

    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "videoInference");
    assert_eq!(submits.len(), 1, "exactly one submit: a second bills twice");
    let polls = of_type(&tasks, "getResponse");
    assert!(!polls.is_empty());
    assert_eq!(polls[0]["taskUUID"], submits[0]["taskUUID"]);
    assert_eq!(billed.value.bytes, CLIP);
}

#[tokio::test]
async fn a_clip_not_ready_in_time_is_retryable_and_its_retry_polls_the_same_task() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        ),
    )
    .await;
    mount_poll(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/get_response_video_processing.json"),
        ),
        Some(3),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;
    let adapter = video(&server).with_polling(Duration::from_millis(10), Duration::from_millis(15));
    let request = clip_request(SEEDANCE, Duration::from_secs(5));

    let error = adapter.generate(&request).await.unwrap_err();
    assert!(error.retryable, "{error:?}");
    assert_eq!(error.account, Some(ProviderAccountId::from(7)));

    let billed = adapter
        .clone()
        .with_polling(Duration::from_millis(10), Duration::from_secs(5))
        .generate(&request)
        .await
        .unwrap();

    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "videoInference");
    assert_eq!(submits.len(), 1, "the retry looks the clip up again");
    for poll in of_type(&tasks, "getResponse") {
        assert_eq!(poll["taskUUID"], submits[0]["taskUUID"]);
    }
    assert_eq!(billed.value.bytes, CLIP);

    // Once downloaded, the same clip asked for again is a new task.
    adapter
        .clone()
        .with_polling(Duration::from_millis(10), Duration::from_secs(5))
        .generate(&request)
        .await
        .unwrap();
    let tasks = sent_tasks(&server).await;
    assert_eq!(of_type(&tasks, "videoInference").len(), 2);
}

#[tokio::test]
async fn a_task_runware_never_got_is_sent_again_with_the_same_task_uuid() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        )
        .set_delay(Duration::from_secs(3)),
    )
    .await;
    mount_poll(
        &server,
        recorded(400, include_str!("recorded/runware/task_not_found.json")),
        Some(1),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;
    let adapter = RunwareVideo::with_timeout(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(AccountSeven),
        Duration::from_millis(300),
    )
    .with_polling(Duration::from_millis(10), Duration::from_secs(5));

    adapter
        .generate(&clip_request(SEEDANCE, Duration::from_secs(5)))
        .await
        .unwrap();

    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "videoInference");
    assert_eq!(submits.len(), 2);
    assert_eq!(
        submits[0], submits[1],
        "the same task and taskUUID: Runware refuses it if the first arrived"
    );
}

#[tokio::test]
async fn a_server_error_on_submit_keeps_the_clip_so_the_retry_uses_the_same_task_uuid() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .and(body_partial_json(json!([{ "taskType": "videoInference" }])))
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
        Some(1),
    )
    .await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        ),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;
    let adapter = video(&server);
    let request = clip_request(SEEDANCE, Duration::from_secs(5));

    let error = adapter.generate(&request).await.unwrap_err();
    assert!(error.retryable, "{error:?}");
    let billed = adapter.generate(&request).await.unwrap();

    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "videoInference");
    assert_eq!(submits.len(), 2);
    assert_eq!(
        submits[0], submits[1],
        "Runware may have the first: the retry never makes a second taskUUID"
    );
    for poll in of_type(&tasks, "getResponse") {
        assert_eq!(poll["taskUUID"], submits[0]["taskUUID"]);
    }
    assert_eq!(billed.value.bytes, CLIP);
}

#[tokio::test]
async fn a_task_runware_already_has_is_polled() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            400,
            include_str!("recorded/runware/conflict_task_uuid.json"),
        ),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;

    let billed = video(&server)
        .generate(&clip_request(KLING, Duration::from_secs(5)))
        .await
        .unwrap();

    assert_eq!(billed.value.bytes, CLIP);
}

#[tokio::test]
async fn without_a_cost_in_the_answer_the_list_price_is_charged() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        ),
    )
    .await;
    let mut answer: Value = serde_json::from_str(
        &include_str!("recorded/runware/get_response_video_ok.json")
            .replace("{server}", &server.uri()),
    )
    .unwrap();
    answer["data"][0].as_object_mut().unwrap().remove("cost");
    mount_poll(
        &server,
        ResponseTemplate::new(200).set_body_json(answer),
        None,
    )
    .await;
    mount_download(&server).await;

    let billed = video(&server)
        .generate(&clip_request(KLING, Duration::from_secs(7)))
        .await
        .unwrap();

    assert_eq!(billed.cost, Cost::from_micros(420_000), "10 s × $0.042");
}

#[tokio::test]
async fn an_empty_balance_on_submit_is_out_of_credit_on_the_account_whose_key_was_used() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            402,
            include_str!("recorded/runware/insufficient_balance.json"),
        ),
    )
    .await;

    let error = video(&server)
        .generate(&clip_request(SEEDANCE, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert_eq!(error.out_of_credit, Some(Provider::Runware));
    assert_eq!(error.account, Some(ProviderAccountId::from(7)));
    assert_eq!(sent_tasks(&server).await.len(), 1, "nothing is polled");
}

#[tokio::test]
async fn a_full_model_queue_on_submit_is_retried_after_runwares_wait_as_a_new_task() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            429,
            include_str!("recorded/runware/service_overloaded.json"),
        ),
    )
    .await;
    let adapter = video(&server);
    let request = clip_request(SEEDANCE, Duration::from_secs(5));

    let error = adapter.generate(&request).await.unwrap_err();
    assert!(error.retryable);
    assert_eq!(error.retry_after, Some(Duration::from_secs(30)));

    // "rejected before it enters the queue": the retry submits again.
    adapter.generate(&request).await.unwrap_err();
    let tasks = sent_tasks(&server).await;
    assert_eq!(of_type(&tasks, "videoInference").len(), 2);
    assert!(of_type(&tasks, "getResponse").is_empty());
}

#[tokio::test]
async fn an_empty_balance_on_a_poll_is_out_of_credit() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        ),
    )
    .await;
    mount_poll(
        &server,
        recorded(
            402,
            include_str!("recorded/runware/insufficient_balance.json"),
        ),
        None,
    )
    .await;

    let error = video(&server)
        .generate(&clip_request(SEEDANCE, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert_eq!(error.out_of_credit, Some(Provider::Runware));
    assert_eq!(error.account, Some(ProviderAccountId::from(7)));
}

#[tokio::test]
async fn a_rate_limited_poll_is_retryable_and_the_retry_polls_the_same_task() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        ),
    )
    .await;
    mount_poll(
        &server,
        recorded(
            429,
            include_str!("recorded/runware/rate_limit_exceeded.json"),
        )
        .insert_header("retry-after", "12"),
        Some(1),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;
    let adapter = video(&server);
    let request = clip_request(SEEDANCE, Duration::from_secs(5));

    let error = adapter.generate(&request).await.unwrap_err();
    assert!(error.retryable);
    assert_eq!(error.retry_after, Some(Duration::from_secs(12)));
    assert_eq!(error.out_of_credit, None);

    adapter.generate(&request).await.unwrap();
    let tasks = sent_tasks(&server).await;
    assert_eq!(of_type(&tasks, "videoInference").len(), 1);
}

#[tokio::test]
async fn a_clip_whose_generation_failed_is_made_anew_on_the_retry() {
    let server = MockServer::start().await;
    mount_submit(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/video_inference_async.json"),
        ),
    )
    .await;
    mount_poll(
        &server,
        recorded(
            200,
            include_str!("recorded/runware/get_response_video_failed.json"),
        ),
        Some(1),
    )
    .await;
    mount_poll(&server, finished(&server), None).await;
    mount_download(&server).await;
    let adapter = video(&server);
    let request = clip_request(SEEDANCE, Duration::from_secs(5));

    let error = adapter.generate(&request).await.unwrap_err();
    assert!(error.retryable, "an upstream timeout: {error:?}");

    adapter.generate(&request).await.unwrap();
    let tasks = sent_tasks(&server).await;
    let submits = of_type(&tasks, "videoInference");
    assert_eq!(submits.len(), 2, "the failed task is over");
    assert_ne!(submits[0]["taskUUID"], submits[1]["taskUUID"]);
}

#[tokio::test]
async fn a_model_runware_does_not_offer_here_is_refused_before_calling() {
    let server = MockServer::start().await;

    let error = video(&server)
        .generate(&clip_request("klingai:5@3", Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn without_a_saved_runware_account_nothing_is_sent() {
    let server = MockServer::start().await;
    let adapter = RunwareVideo::new(&ProviderEndpoints::all_at(&server.uri()), Arc::new(NoKey));

    let error = adapter
        .generate(&clip_request(SEEDANCE, Duration::from_secs(5)))
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert!(server.received_requests().await.unwrap().is_empty());
}
