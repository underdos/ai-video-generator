//! Telegram: the Operator's notifier and the bot's line to the chat (spec #1,
//! US 87–90).
//!
//! [`TelegramApi`] is what Studio and the bot use: who the bot is, the next
//! updates (long polling), sending a message with inline buttons, and
//! answering a button press. [`HttpTelegram`] is the real adapter for the
//! Telegram Bot API, with the bot token from the Operator's saved keys;
//! [`StandInTelegram`] records what was sent and replays scripted updates,
//! for tests.
//!
//! Messages are plain text (no parse mode, so nothing needs escaping) with
//! the first line in bold. The bot token travels in the URL path, so error
//! messages never quote a request URL.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::keys::{ProviderEndpoints, redact};
use crate::{BoxFuture, KeyStore, Provider, ProviderError};

/// A message for the Operator's chat.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Message {
    /// The first line, in bold, e.g. `✋ Story Gate menunggu`.
    pub title: String,
    /// The lines below the title.
    pub lines: Vec<String>,
    /// Inline keyboard rows.
    pub buttons: Vec<Vec<Button>>,
}

impl Message {
    /// The message as one text: the title, then each line on its own.
    pub fn text(&self) -> String {
        std::iter::once(self.title.as_str())
            .chain(self.lines.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Every button, row by row.
    pub fn all_buttons(&self) -> impl Iterator<Item = &Button> {
        self.buttons.iter().flatten()
    }
}

/// The biggest video a bot may upload to Telegram's cloud Bot API:
/// "up to 50 MB" (<https://core.telegram.org/bots/api#sendvideo>; a local
/// Bot API server lifts it to 2000 MB, which this app does not run). Decimal
/// megabytes, the smaller reading, so a file at the limit is never refused.
pub const MAX_VIDEO_BYTES: u64 = 50 * 1000 * 1000;

/// A video file for the Operator's chat, uploaded from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    pub path: PathBuf,
    /// At most 1024 characters (Telegram's limit for a caption).
    pub caption: String,
    pub width: u32,
    pub height: u32,
    pub duration_secs: u32,
}

/// An inline button under a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Button {
    /// Pressing it sends `data` (at most 64 bytes) back to the bot.
    Action { label: String, data: String },
    /// Opens `url` in the browser.
    Link { label: String, url: String },
}

impl Button {
    pub fn label(&self) -> &str {
        match self {
            Button::Action { label, .. } | Button::Link { label, .. } => label,
        }
    }
}

/// The bot, as Telegram describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotInfo {
    pub id: i64,
    /// Without the `@`.
    pub username: String,
}

/// A chat the bot talks in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub id: i64,
    /// A one-to-one chat with a person (not a group or channel).
    pub private: bool,
    /// The person's name or `@username`, or the group's title.
    pub name: String,
}

/// Something that happened in a chat with the bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    /// Increasing; ask for updates after the last one handled.
    pub id: i64,
    pub event: UpdateEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateEvent {
    /// A text message.
    Text { chat: Chat, text: String },
    /// An inline button was pressed under the bot's message `message`.
    ButtonPressed {
        /// Answer it with [`TelegramApi::answer_button`].
        callback: String,
        chat: Chat,
        message: i64,
        data: String,
    },
    /// Anything else (photos, edits, members joining); ignored.
    Other,
}

/// The Telegram Bot API, as Studio and the bot use it.
pub trait TelegramApi: Send + Sync + 'static {
    /// Who the bot is (also proves the token works).
    fn bot_info(&self) -> BoxFuture<'_, Result<BotInfo, ProviderError>>;

    /// The updates after `offset` (exclusive of those before it), waiting
    /// up to `wait` for one to arrive. Passing an offset confirms every
    /// earlier update, so Telegram does not send it again.
    fn updates(
        &self,
        offset: Option<i64>,
        wait: Duration,
    ) -> BoxFuture<'_, Result<Vec<Update>, ProviderError>>;

    /// Sends `message` to `chat`; returns the new message's id.
    fn send<'a>(
        &'a self,
        chat: i64,
        message: &'a Message,
    ) -> BoxFuture<'a, Result<i64, ProviderError>>;

    /// Uploads `video` to `chat`; returns the new message's id. A file
    /// over [`video_limit`](Self::video_limit) is refused by Telegram, so
    /// callers check the size first.
    fn send_video<'a>(
        &'a self,
        chat: i64,
        video: &'a Video,
    ) -> BoxFuture<'a, Result<i64, ProviderError>>;

    /// The biggest video, in bytes, this bot can upload.
    fn video_limit(&self) -> u64 {
        MAX_VIDEO_BYTES
    }

    /// Answers a button press, showing `text` briefly in the chat.
    fn answer_button<'a>(
        &'a self,
        callback: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<(), ProviderError>>;

    /// Removes the buttons under the bot's message `message` in `chat`.
    fn remove_buttons(&self, chat: i64, message: i64) -> BoxFuture<'_, Result<(), ProviderError>>;
}

/// Used until a real adapter is set: every call fails, fatally.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableTelegram;

fn unavailable<T: Send + 'static>() -> BoxFuture<'static, Result<T, ProviderError>> {
    Box::pin(std::future::ready(Err(ProviderError::fatal(
        "Telegram is not set up",
    ))))
}

impl TelegramApi for UnavailableTelegram {
    fn bot_info(&self) -> BoxFuture<'_, Result<BotInfo, ProviderError>> {
        unavailable()
    }

    fn updates(
        &self,
        _: Option<i64>,
        _: Duration,
    ) -> BoxFuture<'_, Result<Vec<Update>, ProviderError>> {
        unavailable()
    }

    fn send<'a>(&'a self, _: i64, _: &'a Message) -> BoxFuture<'a, Result<i64, ProviderError>> {
        unavailable()
    }

    fn send_video<'a>(&'a self, _: i64, _: &'a Video) -> BoxFuture<'a, Result<i64, ProviderError>> {
        unavailable()
    }

    fn answer_button<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> BoxFuture<'a, Result<(), ProviderError>> {
        unavailable()
    }

    fn remove_buttons(&self, _: i64, _: i64) -> BoxFuture<'_, Result<(), ProviderError>> {
        unavailable()
    }
}

/// How long a request may take on top of a long poll's wait.
const TIMEOUT: Duration = Duration::from_secs(15);

/// How long an upload may take (a preview is a few MB, but phones' uplinks
/// are not what the server has; the server's is).
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(120);

enum Payload {
    Json(Value),
    Upload(reqwest::multipart::Form),
}

/// The real adapter: the Telegram Bot API at `endpoints.telegram`.
#[derive(Clone)]
pub struct HttpTelegram {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
}

impl std::fmt::Debug for HttpTelegram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpTelegram")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl HttpTelegram {
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: endpoints.telegram.trim_end_matches('/').to_owned(),
            keys,
        }
    }

    /// Calls the Bot API method `method` with `body`; returns its `result`.
    async fn call(
        &self,
        method: &str,
        body: Value,
        wait: Duration,
    ) -> Result<Value, ProviderError> {
        self.post(method, Payload::Json(body), wait).await
    }

    async fn post(
        &self,
        method: &str,
        payload: Payload,
        wait: Duration,
    ) -> Result<Value, ProviderError> {
        let token = self
            .keys
            .api_key(Provider::Telegram)
            .await?
            .ok_or_else(|| ProviderError::fatal("no Telegram bot token is saved"))?;
        let request = self
            .client
            .post(format!("{}/bot{token}/{method}", self.base_url))
            .timeout(wait + TIMEOUT);
        let request = match payload {
            Payload::Json(body) => request.json(&body),
            Payload::Upload(form) => request.timeout(UPLOAD_TIMEOUT).multipart(form),
        };
        let response = request
            .send()
            .await
            .map_err(|error| request_failed(method, &error))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status.is_success() && body.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(body.get("result").cloned().unwrap_or(Value::Null));
        }
        Err(classify(method, status, &body, &token))
    }

    async fn send_video_now(&self, chat: i64, video: &Video) -> Result<i64, ProviderError> {
        let bytes = tokio::fs::read(&video.path).await.map_err(|error| {
            ProviderError::fatal(format!(
                "Telegram sendVideo: the video file cannot be read ({})",
                error.kind()
            ))
        })?;
        let name = video
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("video.mp4")
            .to_owned();
        let file = reqwest::multipart::Part::bytes(bytes)
            .file_name(name)
            .mime_str("video/mp4")
            .map_err(|_| ProviderError::fatal("Telegram sendVideo: bad media type"))?;
        let form = reqwest::multipart::Form::new()
            .text("chat_id", chat.to_string())
            .text("caption", video.caption.clone())
            .text("width", video.width.to_string())
            .text("height", video.height.to_string())
            .text("duration", video.duration_secs.to_string())
            .text("supports_streaming", "true")
            .part("video", file);
        let sent = self
            .post("sendVideo", Payload::Upload(form), Duration::ZERO)
            .await?;
        sent.get("message_id")
            .and_then(Value::as_i64)
            .ok_or_else(|| ProviderError::fatal("Telegram sendVideo: no message_id in the answer"))
    }

    async fn send_now(&self, chat: i64, message: &Message) -> Result<i64, ProviderError> {
        let mut body = json!({
            "chat_id": chat,
            "text": message.text(),
            "link_preview_options": { "is_disabled": true },
        });
        let title_length = message.title.encode_utf16().count();
        if title_length > 0 {
            body["entities"] = json!([{ "type": "bold", "offset": 0, "length": title_length }]);
        }
        if !message.buttons.is_empty() {
            body["reply_markup"] = keyboard(&message.buttons);
        }
        let sent = self.call("sendMessage", body, Duration::ZERO).await?;
        sent.get("message_id")
            .and_then(Value::as_i64)
            .ok_or_else(|| {
                ProviderError::fatal("Telegram sendMessage: no message_id in the answer")
            })
    }

    async fn updates_now(
        &self,
        offset: Option<i64>,
        wait: Duration,
    ) -> Result<Vec<Update>, ProviderError> {
        let mut body = json!({
            "timeout": wait.as_secs(),
            "allowed_updates": ["message", "callback_query"],
        });
        if let Some(offset) = offset {
            body["offset"] = json!(offset);
        }
        let result = self.call("getUpdates", body, wait).await?;
        Ok(result
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(update)
            .collect())
    }
}

impl TelegramApi for HttpTelegram {
    fn bot_info(&self) -> BoxFuture<'_, Result<BotInfo, ProviderError>> {
        Box::pin(async move {
            let me = self.call("getMe", json!({}), Duration::ZERO).await?;
            let id = me
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| ProviderError::fatal("Telegram getMe: no bot id in the answer"))?;
            let username = me
                .get("username")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            Ok(BotInfo { id, username })
        })
    }

    fn updates(
        &self,
        offset: Option<i64>,
        wait: Duration,
    ) -> BoxFuture<'_, Result<Vec<Update>, ProviderError>> {
        Box::pin(self.updates_now(offset, wait))
    }

    fn send<'a>(
        &'a self,
        chat: i64,
        message: &'a Message,
    ) -> BoxFuture<'a, Result<i64, ProviderError>> {
        Box::pin(self.send_now(chat, message))
    }

    fn send_video<'a>(
        &'a self,
        chat: i64,
        video: &'a Video,
    ) -> BoxFuture<'a, Result<i64, ProviderError>> {
        Box::pin(self.send_video_now(chat, video))
    }

    fn answer_button<'a>(
        &'a self,
        callback: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<(), ProviderError>> {
        Box::pin(async move {
            let body = json!({ "callback_query_id": callback, "text": text });
            self.call("answerCallbackQuery", body, Duration::ZERO)
                .await
                .map(drop)
        })
    }

    fn remove_buttons(&self, chat: i64, message: i64) -> BoxFuture<'_, Result<(), ProviderError>> {
        Box::pin(async move {
            let body = json!({
                "chat_id": chat,
                "message_id": message,
                "reply_markup": { "inline_keyboard": [] },
            });
            self.call("editMessageReplyMarkup", body, Duration::ZERO)
                .await
                .map(drop)
        })
    }
}

fn keyboard(rows: &[Vec<Button>]) -> Value {
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|button| match button {
                    Button::Action { label, data } => {
                        json!({ "text": label, "callback_data": data })
                    }
                    Button::Link { label, url } => json!({ "text": label, "url": url }),
                })
                .collect()
        })
        .collect();
    json!({ "inline_keyboard": rows })
}

fn update(value: &Value) -> Option<Update> {
    let id = value.get("update_id")?.as_i64()?;
    let event = if let Some(message) = value.get("message") {
        match (
            chat(message.get("chat")),
            message.get("text").and_then(Value::as_str),
        ) {
            (Some(chat), Some(text)) => UpdateEvent::Text {
                chat,
                text: text.to_owned(),
            },
            _ => UpdateEvent::Other,
        }
    } else if let Some(query) = value.get("callback_query") {
        let message = query.get("message");
        match (
            query.get("id").and_then(Value::as_str),
            message.and_then(|message| chat(message.get("chat"))),
            message
                .and_then(|message| message.get("message_id"))
                .and_then(Value::as_i64),
            query.get("data").and_then(Value::as_str),
        ) {
            (Some(callback), Some(chat), Some(message), Some(data)) => UpdateEvent::ButtonPressed {
                callback: callback.to_owned(),
                chat,
                message,
                data: data.to_owned(),
            },
            _ => UpdateEvent::Other,
        }
    } else {
        UpdateEvent::Other
    };
    Some(Update { id, event })
}

fn chat(value: Option<&Value>) -> Option<Chat> {
    let value = value?;
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let name = match (
        text("title"),
        text("first_name"),
        text("last_name"),
        text("username"),
    ) {
        (Some(title), ..) => title.to_owned(),
        (None, Some(first), Some(last), _) => format!("{first} {last}"),
        (None, Some(first), None, _) => first.to_owned(),
        (None, None, _, Some(username)) => format!("@{username}"),
        _ => String::new(),
    };
    Some(Chat {
        id: value.get("id")?.as_i64()?,
        private: text("type") == Some("private"),
        name,
    })
}

/// A request that got no answer, described without its URL (it holds the
/// bot token).
fn request_failed(method: &str, error: &reqwest::Error) -> ProviderError {
    let reason = if error.is_timeout() {
        "Telegram did not answer in time"
    } else if error.is_connect() {
        "could not connect to Telegram"
    } else if error.is_builder() {
        return ProviderError::fatal(format!(
            "Telegram {method}: the bot token contains characters that are not allowed"
        ));
    } else {
        "the request to Telegram failed"
    };
    ProviderError::retryable(format!("Telegram {method}: {reason}"))
}

/// Rate limits, conflicts (another poller), and outages are worth trying
/// again; a refused token, an unknown chat, or a bot the Operator blocked
/// are not.
fn classify(method: &str, status: StatusCode, body: &Value, token: &str) -> ProviderError {
    let code = body
        .get("error_code")
        .and_then(Value::as_u64)
        .and_then(|code| u16::try_from(code).ok())
        .and_then(|code| StatusCode::from_u16(code).ok())
        .unwrap_or(status);
    let description = body
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_else(|| code.canonical_reason().unwrap_or("error"));
    let mut message = format!(
        "Telegram {method}: {} {}",
        code.as_u16(),
        redact(description, token)
    );
    if let Some(after) = body
        .pointer("/parameters/retry_after")
        .and_then(Value::as_u64)
    {
        message.push_str(&format!(" (coba lagi dalam {after} s)"));
    }
    // 409: another poll is running; it ends soon.
    if crate::transient(code) || code == StatusCode::CONFLICT {
        ProviderError::retryable(message)
    } else {
        ProviderError::fatal(message)
    }
}

/// A scriptable Telegram for tests: records every message, answer, and
/// removed keyboard; hands out the updates a test queued. Clones share
/// their state.
#[derive(Debug, Clone, Default)]
pub struct StandInTelegram {
    state: Arc<Mutex<StandInState>>,
}

#[derive(Debug, Default)]
struct StandInState {
    updates: VecDeque<UpdateEvent>,
    next_update: i64,
    next_message: i64,
    failures: VecDeque<ProviderError>,
    sent: Vec<SentMessage>,
    videos: Vec<SentVideo>,
    video_limit: Option<u64>,
    answers: Vec<String>,
    removed: Vec<(i64, i64)>,
}

/// A message the stand-in was asked to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMessage {
    pub chat: i64,
    pub id: i64,
    pub message: Message,
}

/// A video the stand-in was asked to send. Message and video ids come from
/// one counter, so comparing them tells which went out first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentVideo {
    pub chat: i64,
    pub id: i64,
    pub video: Video,
}

impl StandInTelegram {
    /// The bot the stand-in claims to be.
    pub const BOT: &str = "stand_in_bot";
    pub const BOT_ID: i64 = 7_000_001;

    pub fn new() -> Self {
        Self::default()
    }

    /// Queues an update for the next [`TelegramApi::updates`] call.
    pub fn push(&self, event: UpdateEvent) {
        self.lock().updates.push_back(event);
    }

    /// The next `times` sends fail with `error`.
    pub fn fail_next_sends(&self, times: u32, error: ProviderError) {
        let mut state = self.lock();
        for _ in 0..times {
            state.failures.push_back(error.clone());
        }
    }

    /// Every message sent so far, in order.
    pub fn sent(&self) -> Vec<SentMessage> {
        self.lock().sent.clone()
    }

    /// Every video sent so far, in order.
    pub fn sent_videos(&self) -> Vec<SentVideo> {
        self.lock().videos.clone()
    }

    /// Changes the biggest video the stand-in accepts (default
    /// [`MAX_VIDEO_BYTES`]).
    pub fn set_video_limit(&self, bytes: u64) {
        self.lock().video_limit = Some(bytes);
    }

    /// The texts button presses were answered with, in order.
    pub fn answers(&self) -> Vec<String> {
        self.lock().answers.clone()
    }

    /// `(chat, message)` of every message whose buttons were removed.
    pub fn removed_buttons(&self) -> Vec<(i64, i64)> {
        self.lock().removed.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StandInState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl TelegramApi for StandInTelegram {
    fn bot_info(&self) -> BoxFuture<'_, Result<BotInfo, ProviderError>> {
        Box::pin(std::future::ready(Ok(BotInfo {
            id: Self::BOT_ID,
            username: Self::BOT.to_owned(),
        })))
    }

    fn updates(
        &self,
        offset: Option<i64>,
        _wait: Duration,
    ) -> BoxFuture<'_, Result<Vec<Update>, ProviderError>> {
        let mut state = self.lock();
        let first = offset.unwrap_or(state.next_update).max(state.next_update);
        state.next_update = first;
        let mut updates = Vec::new();
        while let Some(event) = state.updates.pop_front() {
            updates.push(Update {
                id: state.next_update,
                event,
            });
            state.next_update += 1;
        }
        Box::pin(std::future::ready(Ok(updates)))
    }

    fn send<'a>(
        &'a self,
        chat: i64,
        message: &'a Message,
    ) -> BoxFuture<'a, Result<i64, ProviderError>> {
        let mut state = self.lock();
        let result = match state.failures.pop_front() {
            Some(error) => Err(error),
            None => {
                state.next_message += 1;
                let id = state.next_message;
                state.sent.push(SentMessage {
                    chat,
                    id,
                    message: message.clone(),
                });
                Ok(id)
            }
        };
        Box::pin(std::future::ready(result))
    }

    fn send_video<'a>(
        &'a self,
        chat: i64,
        video: &'a Video,
    ) -> BoxFuture<'a, Result<i64, ProviderError>> {
        let mut state = self.lock();
        let result = match state.failures.pop_front() {
            Some(error) => Err(error),
            None => {
                state.next_message += 1;
                let id = state.next_message;
                state.videos.push(SentVideo {
                    chat,
                    id,
                    video: video.clone(),
                });
                Ok(id)
            }
        };
        Box::pin(std::future::ready(result))
    }

    fn video_limit(&self) -> u64 {
        self.lock().video_limit.unwrap_or(MAX_VIDEO_BYTES)
    }

    fn answer_button<'a>(
        &'a self,
        _callback: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<(), ProviderError>> {
        self.lock().answers.push(text.to_owned());
        Box::pin(std::future::ready(Ok(())))
    }

    fn remove_buttons(&self, chat: i64, message: i64) -> BoxFuture<'_, Result<(), ProviderError>> {
        self.lock().removed.push((chat, message));
        Box::pin(std::future::ready(Ok(())))
    }
}
