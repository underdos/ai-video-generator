//! Seam 2: key validation on save, for each real adapter, against a local
//! mock HTTP server serving recorded provider responses (spec #1, US 4).

use providers::keys::{
    Credentials, HttpKeyValidator, KeyCheck, KeyValidator, Provider, ProviderEndpoints,
};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-test-0123456789abcdefQx2";

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

async fn check(server: &MockServer, provider: Provider, key: &str) -> KeyCheck {
    HttpKeyValidator::new(ProviderEndpoints::all_at(&server.uri()))
        .check(provider, key)
        .await
}

#[tokio::test]
async fn anthropic_key_is_valid_when_the_models_list_answers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("x-api-key", KEY))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/models_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let result = check(&server, Provider::Anthropic, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: None
        }
    );
}

#[tokio::test]
async fn anthropic_rejection_carries_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(recorded(
            401,
            include_str!("recorded/anthropic/unauthorized.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::Anthropic, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: invalid x-api-key".into()
        }
    );
}

#[tokio::test]
async fn an_overloaded_provider_cannot_verify_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(recorded(
            529,
            include_str!("recorded/anthropic/overloaded.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::Anthropic, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Unavailable {
            reason: "529: Overloaded".into()
        }
    );
}

#[tokio::test]
async fn fal_key_is_valid_when_pricing_answers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models/pricing"))
        .and(query_param("endpoint_id", "fal-ai/flux/dev"))
        .and(header("authorization", format!("Key {KEY}").as_str()))
        .respond_with(recorded(200, include_str!("recorded/fal/pricing_ok.json")))
        .expect(1)
        .mount(&server)
        .await;

    let result = check(&server, Provider::Fal, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: None
        }
    );
}

#[tokio::test]
async fn fal_rejection_carries_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models/pricing"))
        .respond_with(recorded(
            401,
            include_str!("recorded/fal/unauthorized.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::Fal, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: Invalid API key".into()
        }
    );
}

#[tokio::test]
async fn elevenlabs_key_is_valid_and_reports_quota_used() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/user/subscription"))
        .and(header("xi-api-key", KEY))
        .respond_with(recorded(
            200,
            include_str!("recorded/elevenlabs/subscription_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let result = check(&server, Provider::ElevenLabs, KEY).await;

    // 82 140 of 100 000 characters used this period.
    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: Some(82)
        }
    );
}

#[tokio::test]
async fn elevenlabs_rejection_carries_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/user/subscription"))
        .respond_with(recorded(
            401,
            include_str!("recorded/elevenlabs/unauthorized.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::ElevenLabs, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: Invalid API key".into()
        }
    );
}

#[tokio::test]
async fn youtube_key_is_valid_when_the_most_popular_chart_answers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .and(query_param("chart", "mostPopular"))
        .and(query_param("key", KEY))
        .respond_with(recorded(
            200,
            include_str!("recorded/youtube/videos_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let result = check(&server, Provider::YouTube, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: None
        }
    );
}

#[tokio::test]
async fn youtube_rejection_carries_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .respond_with(recorded(
            400,
            include_str!("recorded/youtube/key_invalid.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::YouTube, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "400 Bad Request: API key not valid. Please pass a valid API key.".into()
        }
    );
}

#[tokio::test]
async fn youtube_key_without_the_api_enabled_is_rejected() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .respond_with(recorded(
            403,
            include_str!("recorded/youtube/api_not_enabled.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::YouTube, KEY).await;

    assert!(
        matches!(&result, KeyCheck::Rejected { reason } if reason.starts_with("403 Forbidden: YouTube Data API v3 has not been used")),
        "{result:?}"
    );
}

#[tokio::test]
async fn youtube_key_with_todays_quota_used_up_is_valid_with_full_quota() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .respond_with(recorded(
            403,
            include_str!("recorded/youtube/quota_exceeded.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::YouTube, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: Some(100)
        }
    );
}

#[tokio::test]
async fn a_reason_never_repeats_the_key() {
    let server = MockServer::start().await;
    let echoing = format!(
        r#"{{"error":{{"code":400,"message":"Bad key {KEY}","errors":[{{"reason":"badRequest"}}]}}}}"#
    );
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .respond_with(recorded(400, &echoing))
        .mount(&server)
        .await;

    let result = check(&server, Provider::YouTube, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "400 Bad Request: Bad key ••••".into()
        }
    );
}

#[tokio::test]
async fn an_unreachable_provider_cannot_verify_the_key_and_the_reason_hides_it() {
    // Nothing listens on the discard port; YouTube puts the key in the URL.
    let validator = HttpKeyValidator::new(ProviderEndpoints::all_at("http://127.0.0.1:9"));

    let result = validator.check(Provider::YouTube, KEY).await;

    match result {
        KeyCheck::Unavailable { reason } => assert!(!reason.contains(KEY), "{reason}"),
        other => panic!("expected Unavailable, got {other:?}"),
    }
}

#[tokio::test]
async fn azure_key_is_valid_when_its_regions_voice_list_answers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cognitiveservices/voices/list"))
        .and(header("Ocp-Apim-Subscription-Key", KEY))
        .respond_with(recorded(
            200,
            include_str!("recorded/azure/voices_list.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let result = HttpKeyValidator::new(ProviderEndpoints::all_at(&server.uri()))
        .check_credentials(
            Provider::AzureSpeech,
            &Credentials::in_region(KEY, "southeastasia"),
        )
        .await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: None
        }
    );
}

#[tokio::test]
async fn azure_key_of_another_region_is_rejected() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cognitiveservices/voices/list"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let result = HttpKeyValidator::new(ProviderEndpoints::all_at(&server.uri()))
        .check_credentials(
            Provider::AzureSpeech,
            &Credentials::in_region(KEY, "westeurope"),
        )
        .await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "401 Unauthorized".into()
        }
    );
}

#[tokio::test]
async fn azure_key_without_a_valid_region_is_rejected_without_asking() {
    // A region becomes part of the host name, so it is checked first.
    let validator = HttpKeyValidator::new(ProviderEndpoints::all_at("http://127.0.0.1:9"));

    for credentials in [
        Credentials::key(KEY),
        Credentials::in_region(KEY, "evil.example.com/"),
    ] {
        let result = validator
            .check_credentials(Provider::AzureSpeech, &credentials)
            .await;
        assert!(
            matches!(result, KeyCheck::Rejected { .. }),
            "{credentials:?}: {result:?}"
        );
    }
}

#[test]
fn the_azure_host_takes_the_region() {
    assert_eq!(
        ProviderEndpoints::production().azure_speech_in("southeastasia"),
        "https://southeastasia.tts.speech.microsoft.com"
    );
}

#[test]
fn every_provider_round_trips_through_its_slug() {
    for provider in Provider::ALL {
        assert_eq!(Provider::from_slug(provider.slug()), Some(provider));
    }
    assert_eq!(Provider::from_slug("telegram-or-anything-else"), None);
}

#[tokio::test]
async fn google_key_is_valid_when_the_models_list_answers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .and(query_param("pageSize", "1"))
        .and(header("x-goog-api-key", KEY))
        .respond_with(recorded(
            200,
            include_str!("recorded/google/models_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let result = check(&server, Provider::Google, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: None
        }
    );
}

#[tokio::test]
async fn google_rejection_carries_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .respond_with(recorded(
            401,
            include_str!("recorded/google/unauthorized.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::Google, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: The API key is missing, invalid, or expired.".into()
        }
    );
}

#[tokio::test]
async fn google_outage_cannot_verify_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .respond_with(recorded(
            503,
            include_str!("recorded/google/unavailable.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::Google, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Unavailable {
            reason: "503 Service Unavailable: The model is overloaded. Please try again later."
                .into()
        }
    );
}

#[tokio::test]
async fn google_that_does_not_answer_in_time_cannot_verify_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .respond_with(
            recorded(200, include_str!("recorded/google/models_ok.json"))
                .set_delay(std::time::Duration::from_secs(5)),
        )
        .mount(&server)
        .await;
    let validator = HttpKeyValidator::new(ProviderEndpoints::all_at(&server.uri()))
        .with_timeout(std::time::Duration::from_millis(200));

    let result = validator.check(Provider::Google, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Unavailable {
            reason: "the provider did not answer in time".into()
        }
    );
}

/// The JSON body of the one key check sent to Runware.
async fn runware_check_body(server: &MockServer) -> serde_json::Value {
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    serde_json::from_slice(&requests[0].body).unwrap()
}

#[tokio::test]
async fn runware_key_is_valid_when_the_account_details_answer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(recorded(
            200,
            include_str!("recorded/runware/account_details_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let result = check(&server, Provider::Runware, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: None
        }
    );
    // One free task: the account's details, under a fresh UUID.
    let body = runware_check_body(&server).await;
    let tasks = body.as_array().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["taskType"], "accountManagement");
    assert_eq!(tasks[0]["operation"], "getDetails");
    assert!(uuid::Uuid::parse_str(tasks[0]["taskUUID"].as_str().unwrap()).is_ok());
}

#[tokio::test]
async fn runware_rejection_carries_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .respond_with(recorded(
            401,
            include_str!("recorded/runware/invalid_api_key.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::Runware, KEY).await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: Invalid API key. Get one at https://runware.ai/signup"
                .into()
        }
    );
}

#[tokio::test]
async fn runware_outage_cannot_verify_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .respond_with(recorded(
            503,
            include_str!("recorded/runware/server_error.json"),
        ))
        .mount(&server)
        .await;

    let result = check(&server, Provider::Runware, KEY).await;

    assert!(matches!(result, KeyCheck::Unavailable { .. }), "{result:?}");
}
