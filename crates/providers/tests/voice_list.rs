//! Seam 2: listing ElevenLabs voices for a Niche's language (spec #1,
//! US 13) against a local mock HTTP server serving recorded responses.

use providers::voices::{HttpVoiceCatalog, Voice, VoiceCatalog, VoiceListError};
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
        .voices(KEY, language)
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
                id: "pNInz6obpgDQGcFmaJgB".into(),
                name: "Adam".into(),
                description: "Dominant, firm".into(),
                preview_url: Some(
                    "https://storage.googleapis.com/eleven-public-prod/premade/voices/pNInz6obpgDQGcFmaJgB/id-preview.mp3"
                        .into()
                ),
            },
            Voice {
                id: "Xb7hH8MSUJpSbSDYk0k2".into(),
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
        .voices(KEY, "id")
        .await
        .unwrap_err();

    assert!(error.is_retryable(), "{error:?}");
}
