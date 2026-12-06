//! Seam 2: voicing a Line with Azure Speech (spec #41, US 13–14) against a
//! local mock WebSocket server that plays back recorded-style synthesis
//! frames (`docs/research/azure-speech.md` §5): what the adapter sends, the
//! audio and word timings it puts together, the $0 charge, and how quota
//! refusals read.

use std::sync::{Arc, Mutex};

use futures_util::{SinkExt as _, StreamExt as _};
use providers::speech::{AzureSpeech, Speech, SpeechRequest, Voiced, WordTiming};
use providers::{BoxFuture, Cost, KeyStore, Provider, ProviderError};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

const KEY: &str = "4f1c0d2e3b5a69788c1d2e3f4a5b6c7d";
const REGION: &str = "southeastasia";
const VOICE: &str = "id-ID-GadisNeural";
const TEXT: &str = "Halo dunia, apa kabar?";
const MP3: &[u8] = b"ID3\x04\x00\x00fake-mp3-frames";

/// The Operator's saved Azure key and region.
struct Keys;

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = (provider == Provider::AzureSpeech).then(|| KEY.to_owned());
        Box::pin(std::future::ready(Ok(key)))
    }

    fn region(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let region = (provider == Provider::AzureSpeech).then(|| REGION.to_owned());
        Box::pin(std::future::ready(Ok(region)))
    }
}

/// How the mock server answers.
#[derive(Clone, Copy)]
enum Answer {
    /// The recorded synthesis of [`TEXT`].
    Voice,
    /// The upgrade is refused with this status.
    Refuse(u16),
    /// Only the new path is refused with 404; the legacy path voices.
    OnlyLegacyPath,
    /// The service closes with 1007 instead of voicing.
    CloseInvalid,
    /// Audio, but no word boundaries.
    NoWords,
}

/// What the mock server saw.
#[derive(Debug, Default, Clone)]
struct Seen {
    paths: Vec<String>,
    key: Option<String>,
    connection_id: Option<String>,
    /// Text messages from the client: (Path header, body).
    messages: Vec<(String, String)>,
}

async fn azure(answer: Answer) -> (String, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let record = seen.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let record = record.clone();
            tokio::spawn(async move { serve(stream, answer, record).await });
        }
    });
    (format!("http://{address}"), seen)
}

// tungstenite's handshake callback fixes the error type.
#[allow(clippy::result_large_err)]
async fn serve(stream: tokio::net::TcpStream, answer: Answer, seen: Arc<Mutex<Seen>>) {
    let check = |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
        let mut seen = seen.lock().unwrap();
        seen.paths.push(request.uri().path().to_owned());
        let header = |name: &str| {
            request
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        seen.key = header("Ocp-Apim-Subscription-Key");
        seen.connection_id = header("X-ConnectionId");
        let refuse = |status: u16, body: &str| {
            let mut response = ErrorResponse::new(Some(body.to_owned()));
            *response.status_mut() = StatusCode::from_u16(status).unwrap();
            Err(response)
        };
        match answer {
            Answer::Refuse(status) => refuse(status, include_str!("recorded/azure/tts_429.json")),
            Answer::OnlyLegacyPath if request.uri().path() != AzureSpeech::LEGACY_PATH => {
                refuse(404, "")
            }
            _ => Ok(response),
        }
    };
    let Ok(mut socket) = tokio_tungstenite::accept_hdr_async(stream, check).await else {
        return;
    };
    // speech.config, synthesis.context, ssml.
    for _ in 0..3 {
        let Some(Ok(Message::Text(text))) = socket.next().await else {
            return;
        };
        let (headers, body) = text.as_str().split_once("\r\n\r\n").unwrap();
        let path = headers
            .lines()
            .find_map(|line| line.strip_prefix("Path: "))
            .unwrap_or_default()
            .to_owned();
        seen.lock().unwrap().messages.push((path, body.to_owned()));
    }
    let request_id = "0f8fad5bd9cb469fa16570867728950e";
    let text = |path: &str, body: &str| {
        Message::text(format!(
            "Path: {path}\r\nX-RequestId: {request_id}\r\nContent-Type: application/json\r\n\r\n{body}"
        ))
    };
    let audio = |bytes: &[u8]| {
        let headers = format!(
            "Path: audio\r\nX-RequestId: {request_id}\r\nX-StreamId: 5c0a61e5d6214d0d9d3f2e6b8a1c4f77\r\n"
        );
        let mut frame = u16::try_from(headers.len()).unwrap().to_be_bytes().to_vec();
        frame.extend_from_slice(headers.as_bytes());
        frame.extend_from_slice(bytes);
        Message::binary(frame)
    };
    if let Answer::CloseInvalid = answer {
        let _ = socket
            .send(Message::Close(Some(CloseFrame {
                code: CloseCode::Invalid,
                reason: "bad voice".into(),
            })))
            .await;
        return;
    }
    let mut frames = vec![
        text("turn.start", r#"{"context":{"serviceTag":"7d3b"}}"#),
        text(
            "response",
            r#"{"context":{"serviceTag":"7d3b"},"audio":{"type":"inline","streamId":"5c0a61e5d6214d0d9d3f2e6b8a1c4f77"}}"#,
        ),
    ];
    if !matches!(answer, Answer::NoWords) {
        frames.push(text(
            "audio.metadata",
            include_str!("recorded/azure/metadata_words_1.json"),
        ));
    }
    frames.push(audio(&MP3[..8]));
    if !matches!(answer, Answer::NoWords) {
        frames.push(text(
            "audio.metadata",
            include_str!("recorded/azure/metadata_words_2.json"),
        ));
    }
    frames.push(audio(&MP3[8..]));
    frames.push(audio(&[]));
    frames.push(text("turn.end", ""));
    for frame in frames {
        if socket.send(frame).await.is_err() {
            return;
        }
    }
    // Wait for the client to close.
    while let Some(Ok(message)) = socket.next().await {
        if message.is_close() {
            break;
        }
    }
}

fn line() -> SpeechRequest {
    SpeechRequest {
        text: TEXT.into(),
        voice: VOICE.into(),
        language: "id".into(),
    }
}

fn word(word: &str, start_ms: u32, end_ms: u32) -> WordTiming {
    WordTiming {
        word: word.into(),
        start_ms,
        end_ms,
    }
}

#[tokio::test]
async fn a_line_is_voiced_over_the_websocket_with_word_timings_and_costs_nothing() {
    let (host, seen) = azure(Answer::Voice).await;

    let billed = AzureSpeech::new(&host, Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap();

    assert_eq!(billed.provider, Provider::AzureSpeech);
    assert_eq!(billed.cost, Cost::ZERO);
    let Voiced {
        audio,
        duration_ms,
        words,
    } = billed.value;
    assert_eq!(audio.bytes, MP3);
    assert_eq!(audio.extension, "mp3");
    assert_eq!(duration_ms, 2100);
    // The comma's punctuation boundary is not a word.
    assert_eq!(
        words,
        vec![
            word("Halo", 100, 437),
            word("dunia", 450, 875),
            word("apa", 1125, 1412),
            word("kabar", 1425, 1925),
        ]
    );

    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.paths, vec![AzureSpeech::PATH.to_owned()]);
    assert_eq!(seen.key.as_deref(), Some(KEY));
    let connection_id = seen.connection_id.expect("an X-ConnectionId");
    assert_eq!(connection_id.len(), 32);
    assert!(connection_id.chars().all(|c| c.is_ascii_hexdigit()));
    let paths: Vec<&str> = seen
        .messages
        .iter()
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(paths, vec!["speech.config", "synthesis.context", "ssml"]);
    let context: serde_json::Value = serde_json::from_str(&seen.messages[1].1).unwrap();
    assert_eq!(
        context.pointer("/synthesis/audio/metadataOptions/wordBoundaryEnabled"),
        Some(&serde_json::Value::Bool(true))
    );
    assert_eq!(
        context.pointer("/synthesis/audio/outputFormat"),
        Some(&serde_json::json!(AzureSpeech::OUTPUT_FORMAT))
    );
    let ssml = &seen.messages[2].1;
    assert!(ssml.contains("xml:lang='id-ID'"), "{ssml}");
    assert!(
        ssml.contains(&format!("<voice name='{VOICE}'>{TEXT}</voice>")),
        "{ssml}"
    );
}

#[tokio::test]
async fn the_legacy_websocket_path_is_tried_when_the_new_one_is_not_found() {
    let (host, seen) = azure(Answer::OnlyLegacyPath).await;

    let billed = AzureSpeech::new(&host, Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap();

    assert_eq!(billed.value.words.len(), 4);
    assert_eq!(
        seen.lock().unwrap().paths,
        vec![AzureSpeech::PATH, AzureSpeech::LEGACY_PATH]
    );
}

#[tokio::test]
async fn a_quota_refusal_names_azures_free_quota_and_fails_the_line() {
    let (host, _) = azure(Answer::Refuse(403)).await;

    let error = AzureSpeech::new(&host, Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("free quota"), "{}", error.message);
    assert!(error.message.contains("F0"), "{}", error.message);
}

#[tokio::test]
async fn a_rate_limit_names_the_free_quota_and_is_worth_retrying() {
    let (host, _) = azure(Answer::Refuse(429)).await;

    let error = AzureSpeech::new(&host, Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
    assert!(error.message.contains("free quota"), "{}", error.message);
}

#[tokio::test]
async fn a_bad_key_or_region_is_fatal_and_never_repeats_the_key() {
    let (host, _) = azure(Answer::Refuse(401)).await;

    let error = AzureSpeech::new(&host, Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert!(error.message.contains("region"), "{}", error.message);
    assert!(!error.message.contains(KEY));
}

#[tokio::test]
async fn a_request_azure_cannot_use_is_fatal() {
    let (host, _) = azure(Answer::CloseInvalid).await;

    let error = AzureSpeech::new(&host, Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("1007"), "{}", error.message);
}

#[tokio::test]
async fn audio_without_word_timings_fails_instead_of_leaving_captions_empty() {
    let (host, _) = azure(Answer::NoWords).await;

    let error = AzureSpeech::new(&host, Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap_err();

    assert!(!error.retryable, "{error:?}");
    assert!(error.message.contains("word timings"), "{}", error.message);
}

#[tokio::test]
async fn an_unreachable_azure_is_worth_retrying() {
    let error = AzureSpeech::new("http://127.0.0.1:9", Arc::new(Keys))
        .speak(&line())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn without_a_saved_key_nothing_is_sent() {
    struct NoKeys;
    impl KeyStore for NoKeys {
        fn api_key(&self, _: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
            Box::pin(std::future::ready(Ok(None)))
        }
    }
    let (host, seen) = azure(Answer::Voice).await;

    let error = AzureSpeech::new(&host, Arc::new(NoKeys))
        .speak(&line())
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert!(seen.lock().unwrap().paths.is_empty());
}
