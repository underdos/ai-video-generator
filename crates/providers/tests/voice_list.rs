//! Seam 2: listing ElevenLabs and Azure Speech voices for a Niche's
//! language (spec #1, US 13; spec #41, US 12) against a local mock HTTP
//! server serving recorded responses.

use providers::keys::Credentials;
use providers::voices::{
    AzureVoiceCatalog, HttpVoiceCatalog, Voice, VoiceCatalog, VoiceId, VoiceListError,
    VoiceProvider,
};
use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk_3f9a1c0d2e4b5a6978c1d2e3f4a5b6c7d8e9f0a1b2c3";

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

/// Serves the two recorded pages of the voice list.
async fn voice_library() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/voices"))
        .and(header("xi-api-key", KEY))
        .and(query_param("page_size", "100"))
        .and(query_param_is_missing("next_page_token"))
        .respond_with(recorded(
            200,
            include_str!("recorded/elevenlabs/voices_page1.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/voices"))
        .and(header("xi-api-key", KEY))
        .and(query_param("next_page_token", "cGFnZS0y"))
        .respond_with(recorded(
            200,
            include_str!("recorded/elevenlabs/voices_page2.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    server
}

async fn voices(server: &MockServer, language: &str) -> Result<Vec<Voice>, VoiceListError> {
    HttpVoiceCatalog::new(&server.uri())
        .voices(&Credentials::key(KEY), language)
        .await
}

#[tokio::test]
async fn indonesian_voices_are_the_ones_verified_or_labelled_for_indonesian() {
    let server = voice_library().await;

    let voices = voices(&server, "id").await.unwrap();

    assert_eq!(
        voices,
        vec![
            Voice {
                id: "elevenlabs:pNInz6obpgDQGcFmaJgB".into(),
                name: "Adam".into(),
                description: "Dominant, firm".into(),
                preview_url: Some(
                    "https://storage.googleapis.com/eleven-public-prod/premade/voices/pNInz6obpgDQGcFmaJgB/id-preview.mp3"
                        .into()
                ),
            },
            Voice {
                id: "elevenlabs:Xb7hH8MSUJpSbSDYk0k2".into(),
                name: "Budi Narator".into(),
                description: "deep, middle aged, male".into(),
                preview_url: Some(
                    "https://storage.googleapis.com/eleven-public-prod/custom/voices/Xb7hH8MSUJpSbSDYk0k2/preview.mp3"
                        .into()
                ),
            },
        ]
    );
}

#[tokio::test]
async fn a_voice_without_a_preview_in_the_language_falls_back_to_its_general_preview() {
    let server = voice_library().await;

    let voices = voices(&server, "en").await.unwrap();

    let names: Vec<_> = voices.iter().map(|voice| voice.name.as_str()).collect();
    assert_eq!(names, ["Adam", "Sarah"]);
    assert_eq!(
        voices[0].preview_url.as_deref(),
        Some(
            "https://storage.googleapis.com/eleven-public-prod/premade/voices/pNInz6obpgDQGcFmaJgB/en-preview.mp3"
        )
    );
    assert_eq!(
        voices[1].preview_url.as_deref(),
        Some(
            "https://storage.googleapis.com/eleven-public-prod/premade/voices/EXAVITQu4vr4xnSDxMaL/01a3e33c-6e99-4ee7-8543-ff2216a32186.mp3"
        )
    );
}

#[tokio::test]
async fn a_refused_key_is_a_fatal_error_with_the_providers_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/voices"))
        .respond_with(recorded(
            401,
            include_str!("recorded/elevenlabs/unauthorized.json"),
        ))
        .mount(&server)
        .await;

    let error = voices(&server, "id").await.unwrap_err();

    assert_eq!(
        error,
        VoiceListError::Rejected {
            reason: "401 Unauthorized: Invalid API key".into()
        }
    );
    assert!(!error.is_retryable());
}

#[tokio::test]
async fn rate_limits_and_outages_are_retryable() {
    for status in [429, 503] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/voices"))
            .respond_with(ResponseTemplate::new(status))
            .mount(&server)
            .await;

        let error = voices(&server, "id").await.unwrap_err();

        assert!(
            matches!(error, VoiceListError::Unavailable { .. }),
            "{status}: {error:?}"
        );
        assert!(error.is_retryable());
    }
}

#[tokio::test]
async fn an_unreachable_provider_is_retryable() {
    let error = HttpVoiceCatalog::new("http://127.0.0.1:9")
        .voices(&Credentials::key(KEY), "id")
        .await
        .unwrap_err();

    assert!(error.is_retryable(), "{error:?}");
}

const AZURE_KEY: &str = "4f1c0d2e3b5a69788c1d2e3f4a5b6c7d";

async fn azure_voice_list(status: u16, body: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cognitiveservices/voices/list"))
        .and(header("Ocp-Apim-Subscription-Key", AZURE_KEY))
        .respond_with(recorded(status, body))
        .expect(1)
        .mount(&server)
        .await;
    server
}

async fn azure_voices(server: &MockServer, language: &str) -> Result<Vec<Voice>, VoiceListError> {
    AzureVoiceCatalog::new(&server.uri())
        .voices(
            &Credentials::in_region(AZURE_KEY, "southeastasia"),
            language,
        )
        .await
}

#[tokio::test]
async fn azure_indonesian_voices_are_its_standard_id_id_neural_voices() {
    let server = azure_voice_list(200, include_str!("recorded/azure/voices_list.json")).await;

    let voices = azure_voices(&server, "id").await.unwrap();

    // The HD voice (a name with a `:`) is left out; Azure has no samples.
    assert_eq!(
        voices,
        vec![
            Voice {
                id: "azure:id-ID-GadisNeural".into(),
                name: "Gadis".into(),
                description: "id-ID · perempuan".into(),
                preview_url: None,
            },
            Voice {
                id: "azure:id-ID-ArdiNeural".into(),
                name: "Ardi".into(),
                description: "id-ID · laki-laki".into(),
                preview_url: None,
            },
        ]
    );
    assert!(
        voices
            .iter()
            .all(|voice| voice.provider() == Some(VoiceProvider::Azure))
    );
}

#[tokio::test]
async fn azure_english_voices_are_the_en_us_ones() {
    let server = azure_voice_list(200, include_str!("recorded/azure/voices_list.json")).await;

    let ids: Vec<String> = azure_voices(&server, "en")
        .await
        .unwrap()
        .into_iter()
        .map(|voice| voice.id)
        .collect();

    assert_eq!(ids, vec!["azure:en-US-JennyNeural".to_owned()]);
}

#[tokio::test]
async fn an_azure_quota_refusal_is_worth_asking_again_later() {
    let server = azure_voice_list(429, include_str!("recorded/azure/tts_429.json")).await;

    let error = azure_voices(&server, "id").await.unwrap_err();

    assert!(error.is_retryable(), "{error:?}");
}

#[tokio::test]
async fn an_azure_key_from_another_region_is_refused() {
    let server = azure_voice_list(401, "").await;

    let error = azure_voices(&server, "id").await.unwrap_err();

    assert!(!error.is_retryable(), "{error:?}");
}

#[tokio::test]
async fn azure_voices_need_a_region() {
    let error = AzureVoiceCatalog::new("http://127.0.0.1:9")
        .voices(&Credentials::key(AZURE_KEY), "id")
        .await
        .unwrap_err();

    assert!(!error.is_retryable());
}

#[test]
fn voice_ids_carry_their_provider() {
    let azure = VoiceId::parse("azure:id-ID-GadisNeural").unwrap();
    assert_eq!(azure.provider(), VoiceProvider::Azure);
    assert_eq!(azure.name(), "id-ID-GadisNeural");
    assert_eq!(azure.to_string(), "azure:id-ID-GadisNeural");

    let elevenlabs = VoiceId::parse("elevenlabs:JBFqnCBsd6RMkjVDRZzb").unwrap();
    assert_eq!(elevenlabs, VoiceId::elevenlabs("JBFqnCBsd6RMkjVDRZzb"));

    let operator = VoiceId::parse("operator").unwrap();
    assert_eq!(operator.provider(), VoiceProvider::Operator);
    assert_eq!(operator.to_string(), "operator");
}

#[test]
fn a_voice_id_from_before_providers_is_an_elevenlabs_voice() {
    assert_eq!(
        VoiceId::parse("JBFqnCBsd6RMkjVDRZzb").map(|id| id.to_string()),
        Some("elevenlabs:JBFqnCBsd6RMkjVDRZzb".to_owned())
    );
    assert_eq!(VoiceId::parse(""), None);
    assert_eq!(VoiceId::parse("azure:"), None);
    assert_eq!(VoiceId::parse("operator:someone"), None);
}
