//! Azure Speech (free tier F0) voices a Line over the Speech service's
//! WebSocket synthesis protocol, with word boundaries turned on: one
//! connection per Line returns the audio and when each word is spoken
//! (spike #44, `docs/research/azure-speech.md`). Batch synthesis, the only
//! documented REST route with word timings, is not available on F0.
//!
//! The protocol is the one the open-source Speech SDK for JavaScript speaks;
//! it is not a published API contract, so the live check (#43) confirms it.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde::Deserialize;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{self, Message};

use super::{Speech, SpeechRequest, Voiced, WordTiming};
use crate::keys::{azure_host, redact, valid_region};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The real adapter: Azure Speech text to speech over WebSocket. Calls cost
/// nothing within the free tier's 500,000 characters a month, so they are
/// billed at $0.
#[derive(Clone)]
pub struct AzureSpeech {
    /// The text-to-speech host, with `{region}` where the region goes.
    host: String,
    keys: Arc<dyn KeyStore>,
    rate: Arc<RateWindow>,
}

/// A long Line can take a while to voice.
const TIMEOUT: Duration = Duration::from_secs(90);

/// One tick of Azure's clock is 100 ns; a millisecond is 10,000 ticks.
const TICKS_PER_MS: u64 = 10_000;

impl AzureSpeech {
    /// Where the synthesis WebSocket is, below the regional host.
    pub const PATH: &'static str = "/tts/cognitiveservices/websocket/v1";
    /// Where it was until the 2025 SDKs; tried when [`AzureSpeech::PATH`]
    /// is not found.
    pub const LEGACY_PATH: &'static str = "/cognitiveservices/websocket/v1";
    /// 48 kHz MP3, which uses Azure's high-fidelity model.
    pub const OUTPUT_FORMAT: &'static str = "audio-48khz-192kbitrate-mono-mp3";
    /// The free tier allows 20 synthesis requests per 60 seconds.
    pub const FREE_TIER_REQUESTS: usize = 20;
    pub const FREE_TIER_WINDOW: Duration = Duration::from_secs(60);

    /// `host` is Azure's regional text-to-speech host with a `{region}`
    /// placeholder, e.g. `https://{region}.tts.speech.microsoft.com`; the
    /// key and region come from `keys` on every call.
    pub fn new(host: &str, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            host: host.to_owned(),
            keys,
            rate: Arc::new(RateWindow::new(
                Self::FREE_TIER_REQUESTS,
                Self::FREE_TIER_WINDOW,
            )),
        }
    }

    /// Sends at most `requests` Lines per `window` (default: the free
    /// tier's 20 per 60 seconds). Clones share one window.
    pub fn with_rate_limit(mut self, requests: usize, window: Duration) -> Self {
        self.rate = Arc::new(RateWindow::new(requests, window));
        self
    }

    /// The voice that speaks a Line without one: Azure's standard neural
    /// voice for the language.
    pub fn default_voice(language: &str) -> &'static str {
        match language {
            "en" => "en-US-JennyNeural",
            _ => "id-ID-GadisNeural",
        }
    }

    async fn voice(&self, request: &SpeechRequest) -> Result<Billed<Voiced>, ProviderError> {
        let key = self
            .keys
            .api_key(Provider::AzureSpeech)
            .await?
            .ok_or_else(|| ProviderError::fatal("no Azure Speech key is saved"))?;
        let region = self
            .keys
            .region(Provider::AzureSpeech)
            .await?
            .filter(|region| valid_region(region))
            .ok_or_else(|| ProviderError::fatal("no Azure Speech region is saved"))?;
        let voice = match request.voice.trim() {
            "" => Self::default_voice(&request.language),
            voice => voice,
        };
        self.rate.wait().await;
        let host = websocket_host(&azure_host(&self.host, &region));
        let turn = async {
            let mut socket = match connect(&host, Self::PATH, &key).await {
                Err(Refused::Status(StatusCode::NOT_FOUND)) => {
                    connect(&host, Self::LEGACY_PATH, &key).await
                }
                other => other,
            }
            .map_err(|refused| refused.into_error(&key))?;
            let result = synthesise(&mut socket, voice, &request.text).await;
            // The turn is over either way; a failed close changes nothing.
            let _ = socket.close(None).await;
            result
        };
        let voiced = tokio::time::timeout(TIMEOUT, turn).await.map_err(|_| {
            ProviderError::retryable("Azure Speech did not finish the Line in time")
        })??;
        Ok(Billed {
            value: voiced,
            provider: Provider::AzureSpeech,
            cost: Cost::ZERO,
        })
    }
}

impl Speech for AzureSpeech {
    fn speak<'a>(
        &'a self,
        request: &'a SpeechRequest,
    ) -> BoxFuture<'a, Result<Billed<Voiced>, ProviderError>> {
        Box::pin(self.voice(request))
    }
}

impl std::fmt::Debug for AzureSpeech {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AzureSpeech")
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// Explains a quota or rate-limit refusal, which on the free tier is the
/// usual reason Azure says no to a key that worked before (US 14).
const FREE_QUOTA: &str = "Azure Speech's free quota (F0: 500,000 characters a month, \
     20 requests a minute) is used up or was exceeded";

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Why the WebSocket could not be opened.
enum Refused {
    /// Azure answered the upgrade with this status.
    Status(StatusCode),
    /// No answer: network error, bad URL.
    Failed(String),
}

impl Refused {
    fn into_error(self, key: &str) -> ProviderError {
        match self {
            Refused::Status(status) => refusal(status),
            Refused::Failed(reason) => ProviderError::retryable(redact(&reason, key)),
        }
    }
}

/// Azure's refusal of a request with `status`. 403 and 429 are quota or
/// rate limits: 429 is worth trying again later, a 403 (the free quota
/// is used up for the month) is not.
fn refusal(status: StatusCode) -> ProviderError {
    let code = status.as_u16();
    match status {
        StatusCode::TOO_MANY_REQUESTS => ProviderError::retryable(format!(
            "Azure Speech refused the Line ({code}): {FREE_QUOTA}"
        )),
        StatusCode::FORBIDDEN => ProviderError::fatal(format!(
            "Azure Speech refused the Line ({code}): {FREE_QUOTA}"
        )),
        StatusCode::UNAUTHORIZED => ProviderError::fatal(format!(
            "Azure Speech refused the key ({code}): check the key and its region in Settings"
        )),
        _ if status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT => {
            ProviderError::retryable(format!("Azure Speech is unavailable ({code})"))
        }
        _ => ProviderError::fatal(format!("Azure Speech refused the Line ({code})")),
    }
}

/// `https://host` → `wss://host` (and `http` → `ws` for a local mock).
fn websocket_host(host: &str) -> String {
    if let Some(rest) = host.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = host.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        host.to_owned()
    }
}

async fn connect(host: &str, path: &str, key: &str) -> Result<Socket, Refused> {
    let mut request = format!("{host}{path}")
        .into_client_request()
        .map_err(|_| Refused::Failed("the Azure Speech address is not valid".into()))?;
    let headers = request.headers_mut();
    headers.insert(
        "Ocp-Apim-Subscription-Key",
        HeaderValue::from_str(key).map_err(|_| Refused::Status(StatusCode::UNAUTHORIZED))?,
    );
    headers.insert(
        "X-ConnectionId",
        HeaderValue::from_str(&new_id()).map_err(|_| Refused::Failed("bad id".into()))?,
    );
    match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::Error::Http(response)) => Err(Refused::Status(response.status())),
        Err(error) => Err(Refused::Failed(match error {
            tungstenite::Error::Io(_) => "could not connect to Azure Speech".into(),
            tungstenite::Error::Tls(_) => "the TLS connection to Azure Speech failed".into(),
            _ => "the request to Azure Speech failed".into(),
        })),
    }
}

/// One synthesis turn: configuration, the SSML, then the service's audio
/// and metadata until `turn.end`.
async fn synthesise(socket: &mut Socket, voice: &str, text: &str) -> Result<Voiced, ProviderError> {
    let request_id = new_id();
    let lost = |_| ProviderError::retryable("the connection to Azure Speech broke off");
    for (path, content_type, body) in [
        ("speech.config", "application/json", speech_config()),
        ("synthesis.context", "application/json", synthesis_context()),
        ("ssml", "application/ssml+xml", ssml(voice, text)),
    ] {
        socket
            .send(Message::text(text_message(
                path,
                &request_id,
                content_type,
                &body,
            )))
            .await
            .map_err(lost)?;
    }

    let mut audio = Vec::new();
    let mut words = Vec::new();
    let mut session_end_ticks = None;
    loop {
        let Some(message) = socket.next().await else {
            return Err(ProviderError::retryable(
                "Azure Speech closed the connection before the Line was voiced",
            ));
        };
        match message.map_err(lost)? {
            Message::Text(frame) => {
                let (headers, body) = split_text(frame.as_str());
                match header(headers, "Path").as_deref() {
                    Some("audio.metadata") => {
                        read_metadata(body, &mut words, &mut session_end_ticks)?;
                    }
                    Some("turn.end") => break,
                    _ => {}
                }
            }
            Message::Binary(frame) => {
                if let Some((headers, payload)) = split_binary(&frame)
                    && header(headers, "Path").as_deref() == Some("audio")
                {
                    audio.extend_from_slice(payload);
                }
            }
            Message::Close(frame) => {
                let code = frame.map(|frame| frame.code);
                return Err(if code == Some(CloseCode::Invalid) {
                    // 1007: the service could not use the request.
                    ProviderError::fatal(format!(
                        "Azure Speech rejected the request for voice {voice} (1007)"
                    ))
                } else {
                    ProviderError::retryable(
                        "Azure Speech closed the connection before the Line was voiced",
                    )
                });
            }
            _ => {}
        }
    }

    if audio.is_empty() {
        return Err(ProviderError::retryable("Azure Speech returned no audio"));
    }
    if words.is_empty() {
        // Captions and Scene timing need them; this voice will not send
        // them on a second try either.
        return Err(ProviderError::fatal(format!(
            "Azure Speech returned no word timings for voice {voice}"
        )));
    }
    let duration_ms = session_end_ticks
        .map(ticks_to_ms)
        .or_else(|| words.iter().map(|word: &WordTiming| word.end_ms).max())
        .unwrap_or(0);
    Ok(Voiced {
        audio: Media {
            bytes: audio,
            extension: "mp3",
        },
        duration_ms,
        words,
    })
}

#[derive(Deserialize)]
struct Metadata {
    #[serde(rename = "Metadata", default)]
    entries: Vec<MetadataEntry>,
}

#[derive(Deserialize)]
struct MetadataEntry {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(rename = "Data")]
    data: Option<MetadataData>,
}

#[derive(Deserialize)]
struct MetadataData {
    #[serde(rename = "Offset", default)]
    offset: u64,
    #[serde(rename = "Duration", default)]
    duration: u64,
    text: Option<BoundaryText>,
}

#[derive(Deserialize)]
struct BoundaryText {
    #[serde(rename = "Text", default)]
    text: String,
    #[serde(rename = "BoundaryType", default)]
    boundary_type: String,
}

/// Keeps the word boundaries (not punctuation or sentences) and the
/// session's end from one `audio.metadata` message.
fn read_metadata(
    body: &str,
    words: &mut Vec<WordTiming>,
    session_end_ticks: &mut Option<u64>,
) -> Result<(), ProviderError> {
    let metadata: Metadata = serde_json::from_str(body).map_err(|_| {
        ProviderError::retryable("Azure Speech sent metadata that could not be read")
    })?;
    for entry in metadata.entries {
        let Some(data) = entry.data else { continue };
        match entry.kind.as_str() {
            "WordBoundary" => {
                let Some(text) = data.text else { continue };
                if text.boundary_type != "WordBoundary" || text.text.trim().is_empty() {
                    continue;
                }
                words.push(WordTiming {
                    word: text.text,
                    start_ms: ticks_to_ms(data.offset),
                    end_ms: ticks_to_ms(data.offset.saturating_add(data.duration)),
                });
            }
            "SessionEnd" => *session_end_ticks = Some(data.offset),
            _ => {}
        }
    }
    Ok(())
}

fn ticks_to_ms(ticks: u64) -> u32 {
    u32::try_from(ticks / TICKS_PER_MS).unwrap_or(u32::MAX)
}

/// A text message: header lines, a blank line, the body.
fn text_message(path: &str, request_id: &str, content_type: &str, body: &str) -> String {
    format!(
        "Path: {path}\r\nX-RequestId: {request_id}\r\nX-Timestamp: {}\r\nContent-Type: {content_type}\r\n\r\n{body}",
        timestamp()
    )
}

/// The header block and body of a text message.
fn split_text(frame: &str) -> (&str, &str) {
    frame.split_once("\r\n\r\n").unwrap_or((frame, ""))
}

/// The header block and payload of a binary message: a 2-byte big-endian
/// header length, the headers, then the payload.
fn split_binary(frame: &[u8]) -> Option<(&str, &[u8])> {
    let length = usize::from(u16::from_be_bytes([*frame.first()?, *frame.get(1)?]));
    let headers = frame.get(2..2 + length)?;
    let payload = frame.get(2 + length..)?;
    Some((std::str::from_utf8(headers).ok()?, payload))
}

/// The value of header `name` (case-insensitive) in a header block.
fn header(headers: &str, name: &str) -> Option<String> {
    headers.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then(|| value.trim().to_owned())
    })
}

fn speech_config() -> String {
    serde_json::json!({
        "context": {
            "system": {
                "name": "ai-video-generator",
                "version": env!("CARGO_PKG_VERSION"),
                "build": "Rust",
                "lang": "Rust",
            },
            "os": { "platform": "Linux", "name": "ai-video-generator", "version": env!("CARGO_PKG_VERSION") },
        }
    })
    .to_string()
}

fn synthesis_context() -> String {
    serde_json::json!({
        "synthesis": {
            "audio": {
                "outputFormat": AzureSpeech::OUTPUT_FORMAT,
                "metadataOptions": {
                    "wordBoundaryEnabled": true,
                    "punctuationBoundaryEnabled": false,
                    "sentenceBoundaryEnabled": false,
                    "bookmarkEnabled": false,
                    "visemeEnabled": false,
                    "sessionEndEnabled": true,
                },
            },
            "language": { "autoDetection": false },
        }
    })
    .to_string()
}

/// The Line as SSML, spoken by `voice` in the voice's own locale.
fn ssml(voice: &str, text: &str) -> String {
    let locale = voice.splitn(3, '-').take(2).collect::<Vec<_>>().join("-");
    format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='{}'><voice name='{}'>{}</voice></speak>",
        escape(&locale),
        escape(voice),
        escape(text)
    )
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '\'' => escaped.push_str("&apos;"),
            '"' => escaped.push_str("&quot;"),
            c => escaped.push(c),
        }
    }
    escaped
}

/// A request or connection id: 32 hex digits.
fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Now, as `2026-12-06T01:05:27.123Z`.
fn timestamp() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond()
    )
}

/// At most `limit` requests in any `window`: a request that would be one
/// too many waits until the oldest one leaves the window.
struct RateWindow {
    limit: usize,
    window: Duration,
    sent: Mutex<VecDeque<Instant>>,
}

impl RateWindow {
    fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit: limit.max(1),
            window,
            sent: Mutex::new(VecDeque::new()),
        }
    }

    async fn wait(&self) {
        let mut sent = self.sent.lock().await;
        loop {
            let now = Instant::now();
            while sent
                .front()
                .is_some_and(|first| now.duration_since(*first) >= self.window)
            {
                sent.pop_front();
            }
            if sent.len() < self.limit {
                sent.push_back(now);
                return;
            }
            if let Some(first) = sent.front() {
                tokio::time::sleep_until(*first + self.window).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssml_escapes_the_line_and_speaks_in_the_voices_locale() {
        assert_eq!(
            ssml("id-ID-GadisNeural", "Tom & Jerry <3"),
            "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='id-ID'>\
             <voice name='id-ID-GadisNeural'>Tom &amp; Jerry &lt;3</voice></speak>"
        );
    }

    #[test]
    fn a_binary_message_splits_into_headers_and_payload() {
        let headers = b"Path: audio\r\nX-RequestId: abc\r\n";
        let mut frame = u16::try_from(headers.len()).unwrap().to_be_bytes().to_vec();
        frame.extend_from_slice(headers);
        frame.extend_from_slice(&[1, 2, 3]);
        let (parsed, payload) = split_binary(&frame).unwrap();
        assert_eq!(header(parsed, "path").as_deref(), Some("audio"));
        assert_eq!(payload, &[1, 2, 3]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_rate_window_holds_the_request_that_would_be_one_too_many() {
        let window = RateWindow::new(2, Duration::from_secs(60));
        let start = Instant::now();
        window.wait().await;
        window.wait().await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        window.wait().await;
        assert_eq!(start.elapsed(), Duration::from_secs(60));
    }
}
