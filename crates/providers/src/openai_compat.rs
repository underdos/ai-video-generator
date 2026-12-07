//! OpenAI-compatible endpoints: the Operator's own language model servers
//! (vLLM, Ollama, llama.cpp, LM Studio), saved as LLM Custom accounts
//! (spec #64, US 11–13).
//!
//! [`Client`] speaks the two calls the app needs: `GET {base}/models` and
//! `POST {base}/chat/completions` with a JSON schema in `response_format`,
//! and images as `image_url` [`Part`]s. [`Client::check`] tests an
//! [`Endpoint`] before its account is saved, and [`Client::check_vision`]
//! before Quality Check moves to it. [`OpenAiCompatModel`] is the Writer
//! and the Quality Check on the active account, built on [`Client::chat`].
//!
//! The base URL always ends in `/v1` ([`normalise_base_url`]). Private and
//! loopback addresses are allowed: the server is the Operator's own. An
//! endpoint without an API key sends no `Authorization` header.

use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::keys::{ProviderAccountId, reason, redact};
use crate::language_models::LanguageTask;
use crate::{Billed, Cost, KeyStore, Media, Provider, ProviderError, Tokens};

mod quality;
mod writer;

pub use quality::VisionCheck;

/// How long one Penulisan call or Quality Check may take: models on the
/// Operator's own server can be slow.
pub const TIMEOUT: Duration = Duration::from_secs(600);

/// How long one call of [`Client::check`] may take (each of its two).
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(60);

/// The most tokens the check's chat may answer with. Small, but with room
/// for a reasoning model that thinks before it answers.
const CHECK_MAX_TOKENS: u32 = 256;

/// `raw` as a base URL the app calls: `http` or `https` with a host, no
/// credentials, query or fragment; without a trailing `/`, and ending in
/// `/v1` (appended when missing). `None` when it is not such a URL.
pub fn normalise_base_url(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let base = url.as_str().trim_end_matches('/');
    Some(if base.ends_with("/v1") {
        base.to_owned()
    } else {
        format!("{base}/v1")
    })
}

/// Why an [`Endpoint`] could not be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EndpointError {
    #[error("the base URL is not an http or https URL")]
    BaseUrl,
    #[error("the model name is empty")]
    ModelEmpty,
}

/// One OpenAI-compatible server and the model to ask there, with its API
/// key if it needs one. Never prints the key.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    base_url: String,
    model: String,
    api_key: Option<String>,
}

impl Endpoint {
    /// The base URL [normalised](normalise_base_url), the model name
    /// trimmed, and an empty key taken as none.
    pub fn new(base_url: &str, model: &str, api_key: Option<&str>) -> Result<Self, EndpointError> {
        let base_url = normalise_base_url(base_url).ok_or(EndpointError::BaseUrl)?;
        let model = model.trim();
        if model.is_empty() {
            return Err(EndpointError::ModelEmpty);
        }
        let api_key = api_key
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned);
        Ok(Self {
            base_url,
            model: model.to_owned(),
            api_key,
        })
    }

    /// E.g. `http://10.0.0.5:8000/v1`.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base_url)
    }

    fn authorised(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    /// `text` without the key in it.
    fn redact(&self, text: &str) -> String {
        match &self.api_key {
            Some(key) => redact(text, key),
            None => text.to_owned(),
        }
    }
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| ".."))
            .finish()
    }
}

/// The active LLM Custom account, as an adapter reads it for one call:
/// which account (for errors), its name (for messages), and its endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomLlmAccount {
    pub id: ProviderAccountId,
    /// The Operator's name for it, e.g. `Server rumah`.
    pub label: String,
    pub endpoint: Endpoint,
}

/// Who says a chat message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
}

/// One message of a chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: Content,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: Content::Text(content.into()),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: Content::Text(content.into()),
        }
    }

    /// A user message of several parts, e.g. images and then a question.
    pub fn user_parts(parts: Vec<Part>) -> Self {
        Self {
            role: Role::User,
            content: Content::Parts(parts),
        }
    }
}

/// What a message says: plain text (sent as a string), or parts (sent as
/// an array).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Content {
    Text(String),
    Parts(Vec<Part>),
}

/// One part of a message: `{"type": "text", "text": ..}` or `{"type":
/// "image_url", "image_url": {"url": "data:image/jpeg;base64,.."}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Text { text: String },
    ImageUrl { image_url: ImageUrl },
}

impl Part {
    pub fn text(text: impl Into<String>) -> Self {
        Part::Text { text: text.into() }
    }

    /// `media` inline, as a base64 data URL.
    pub fn image(media: &Media) -> Self {
        Part::ImageUrl {
            image_url: ImageUrl {
                url: media.data_uri(),
            },
        }
    }
}

/// Where an image part's image is: here always a data URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageUrl {
    pub url: String,
}

/// A JSON schema the answer must follow, sent as `response_format:
/// {type: "json_schema", json_schema: {name, strict: true, schema}}`.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonSchema {
    /// A short identifier, e.g. `story`.
    pub name: String,
    pub schema: Value,
}

impl JsonSchema {
    pub fn new(name: impl Into<String>, schema: Value) -> Self {
        Self {
            name: name.into(),
            schema,
        }
    }

    fn response_format(&self) -> Value {
        json!({
            "type": "json_schema",
            "json_schema": {"name": self.name, "strict": true, "schema": self.schema},
        })
    }
}

/// One `POST {base}/chat/completions` (the model comes from the
/// [`Endpoint`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub messages: Vec<ChatMessage>,
    pub response_format: Option<JsonSchema>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

impl ChatRequest {
    fn body(&self, model: &str) -> Value {
        let mut body = json!({"model": model, "messages": self.messages});
        if let Some(format) = &self.response_format {
            body["response_format"] = format.response_format();
        }
        if let Some(max_tokens) = self.max_tokens {
            body["max_tokens"] = json!(max_tokens);
        }
        if let Some(temperature) = self.temperature {
            body["temperature"] = json!(temperature);
        }
        body
    }
}

/// Tokens a chat used, as the server reports them (0 when it doesn't).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u32,
    #[serde(default)]
    pub completion_tokens: u32,
}

/// The model's answer to a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatReply {
    /// The first choice's message text.
    pub content: String,
    pub usage: Usage,
    /// E.g. `stop`, or `length` when `max_tokens` cut the answer short.
    pub finish_reason: Option<String>,
}

impl ChatReply {
    /// The answer read as JSON of type `T`, or why it isn't.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_str(self.content.trim()).map_err(|error| {
            let finish = match self.finish_reason.as_deref() {
                Some("length") => " (the answer was cut off at max_tokens)",
                _ => "",
            };
            format!("the answer is not the JSON asked for: {error}{finish}")
        })
    }
}

/// A call to the server that failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// 401 or 403: the server refused the API key (or wants one).
    #[error("the server refused the API key: {reason}")]
    Rejected { reason: String },
    /// No connection, or no answer in time.
    #[error("the server could not be reached: {reason}")]
    Unreachable { reason: String },
    /// Another error status, with the server's own message.
    #[error("the server answered {reason}")]
    Refused { status: u16, reason: String },
    /// A success status with a body that isn't what the API returns.
    #[error("the server's answer could not be read: {reason}")]
    InvalidResponse { reason: String },
}

impl CallError {
    /// The error this failed call is, worded `message`: a refused key is
    /// fatal; no answer, or one that can't be read, is retryable; another
    /// status counts as that status.
    fn into_provider_error(self, message: String) -> ProviderError {
        match self {
            CallError::Rejected { .. } => ProviderError::fatal(message),
            CallError::Unreachable { .. } | CallError::InvalidResponse { .. } => {
                ProviderError::retryable(message)
            }
            CallError::Refused { status, .. } => match StatusCode::from_u16(status) {
                Ok(status) => ProviderError::from_status(status, message),
                Err(_) => ProviderError::fatal(message),
            },
        }
    }
}

impl From<CallError> for ProviderError {
    fn from(error: CallError) -> Self {
        let message = error.to_string();
        error.into_provider_error(message)
    }
}

/// What testing an endpoint found (US 12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointCheck {
    /// It lists the model and answered with the JSON asked for.
    Valid,
    /// It refused the API key (401/403).
    Rejected { reason: String },
    /// It could not be reached, timed out, or failed listing its models.
    Unreachable { reason: String },
    /// Its models list lacks `model`; `available` is what it has.
    ModelMissing {
        model: String,
        available: Vec<String>,
    },
    /// The chat with a JSON schema failed or didn't come back as that JSON.
    NoJsonSchema { reason: String },
}

/// An HTTP client for OpenAI-compatible endpoints.
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    timeout: Duration,
}

impl Client {
    /// Each call gives up after `timeout`.
    pub fn new(timeout: Duration) -> Self {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        Self { http, timeout }
    }

    /// The ids of the models the server serves: `GET {base}/models`.
    pub async fn models(&self, endpoint: &Endpoint) -> Result<Vec<String>, CallError> {
        #[derive(Deserialize)]
        struct Models {
            data: Vec<Model>,
        }
        #[derive(Deserialize)]
        struct Model {
            id: String,
        }

        let request = endpoint.authorised(self.http.get(endpoint.url("models")));
        let body = self.send(endpoint, request).await?;
        let models: Models =
            serde_json::from_value(body).map_err(|error| CallError::InvalidResponse {
                reason: format!("not a models list: {error}"),
            })?;
        Ok(models.data.into_iter().map(|model| model.id).collect())
    }

    /// One chat with the endpoint's model: `POST {base}/chat/completions`.
    pub async fn chat(
        &self,
        endpoint: &Endpoint,
        request: &ChatRequest,
    ) -> Result<ChatReply, CallError> {
        #[derive(Deserialize)]
        struct Completion {
            choices: Vec<Choice>,
            #[serde(default)]
            usage: Option<Usage>,
        }
        #[derive(Deserialize)]
        struct Choice {
            message: Message,
            #[serde(default)]
            finish_reason: Option<String>,
        }
        #[derive(Deserialize)]
        struct Message {
            #[serde(default)]
            content: Option<String>,
        }

        let http = self
            .http
            .post(endpoint.url("chat/completions"))
            .json(&request.body(endpoint.model()));
        let body = self.send(endpoint, endpoint.authorised(http)).await?;
        let completion: Completion =
            serde_json::from_value(body).map_err(|error| CallError::InvalidResponse {
                reason: format!("not a chat completion: {error}"),
            })?;
        let choice =
            completion
                .choices
                .into_iter()
                .next()
                .ok_or_else(|| CallError::InvalidResponse {
                    reason: "the completion has no choices".into(),
                })?;
        Ok(ChatReply {
            content: choice.message.content.unwrap_or_default(),
            usage: completion.usage.unwrap_or_default(),
            finish_reason: choice.finish_reason,
        })
    }

    /// Tests `endpoint` before its account is saved: its models list must
    /// name the model, then one small chat must answer `{"ok": true}`
    /// through a JSON schema.
    pub async fn check(&self, endpoint: &Endpoint) -> EndpointCheck {
        let models = match self.models(endpoint).await {
            Ok(models) => models,
            Err(CallError::Rejected { reason }) => return EndpointCheck::Rejected { reason },
            Err(
                CallError::Unreachable { reason }
                | CallError::Refused { reason, .. }
                | CallError::InvalidResponse { reason },
            ) => return EndpointCheck::Unreachable { reason },
        };
        if !models.iter().any(|model| model == endpoint.model()) {
            return EndpointCheck::ModelMissing {
                model: endpoint.model().to_owned(),
                available: models,
            };
        }

        match self.chat(endpoint, &check_request()).await {
            Ok(reply) => match reply.json::<Value>() {
                Ok(answer) if is_ok_answer(&answer) => EndpointCheck::Valid,
                Ok(answer) => EndpointCheck::NoJsonSchema {
                    reason: format!("the answer {answer} does not follow the schema"),
                },
                Err(reason) => EndpointCheck::NoJsonSchema { reason },
            },
            Err(CallError::Rejected { reason }) => EndpointCheck::Rejected { reason },
            Err(CallError::Unreachable { reason }) => EndpointCheck::Unreachable { reason },
            Err(CallError::Refused { reason, .. } | CallError::InvalidResponse { reason }) => {
                EndpointCheck::NoJsonSchema { reason }
            }
        }
    }

    /// Sends `request` and reads its JSON body, classifying failures.
    async fn send(
        &self,
        endpoint: &Endpoint,
        request: reqwest::RequestBuilder,
    ) -> Result<Value, CallError> {
        let response = request
            .send()
            .await
            .map_err(|error| self.unreachable(endpoint, &error))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| self.unreachable(endpoint, &error))?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        if !status.is_success() {
            let reason = endpoint.redact(&reason(status, body.as_ref().unwrap_or(&Value::Null)));
            return Err(match status {
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => CallError::Rejected { reason },
                _ => CallError::Refused {
                    status: status.as_u16(),
                    reason,
                },
            });
        }
        body.ok_or_else(|| CallError::InvalidResponse {
            reason: "the body is not JSON".into(),
        })
    }

    /// A failed request, described by its innermost cause (e.g.
    /// `Connection refused (os error 111)`), without its URL.
    fn unreachable(&self, endpoint: &Endpoint, error: &reqwest::Error) -> CallError {
        let reason = if error.is_timeout() {
            format!("waktu habis ({} detik)", self.timeout.as_secs().max(1))
        } else {
            let mut cause: &dyn std::error::Error = error;
            while let Some(source) = cause.source() {
                cause = source;
            }
            cause.to_string()
        };
        CallError::Unreachable {
            reason: endpoint.redact(&reason),
        }
    }
}

impl Default for Client {
    /// A client for [`Client::check`]: each call times out after
    /// [`CHECK_TIMEOUT`].
    fn default() -> Self {
        Self::new(CHECK_TIMEOUT)
    }
}

/// The language model on the active LLM Custom account in its key store,
/// read at each call: the Writer (Penulisan) and the Quality Check on LLM
/// Custom (spec #64, US 14–20).
#[derive(Clone)]
pub struct OpenAiCompatModel {
    client: Client,
    keys: Arc<dyn KeyStore>,
}

impl std::fmt::Debug for OpenAiCompatModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompatModel")
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatModel {
    /// The model on the active LLM Custom account in `keys`.
    pub fn new(keys: Arc<dyn KeyStore>) -> Self {
        Self {
            client: Client::new(TIMEOUT),
            keys,
        }
    }

    /// Gives up on a call after `timeout` instead of [`TIMEOUT`].
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = Client::new(timeout);
        self
    }

    /// One call for `task` on the active account: sends `request`, reads
    /// the answer as JSON and `parse`s it, and bills it at $0 under
    /// [`Provider::CustomLlm`] with the tokens the server reports. An
    /// answer that `parse` refuses is retryable, like a server that is down
    /// or too slow; a refused key or request is fatal. Every error names
    /// the account.
    async fn ask<T>(
        &self,
        task: LanguageTask,
        request: &ChatRequest,
        parse: impl FnOnce(&Value) -> Option<T>,
    ) -> Result<Billed<T>, ProviderError> {
        let account = self.keys.custom_llm().await?.ok_or_else(|| {
            ProviderError::fatal(format!(
                "Belum ada akun LLM Custom aktif: tambahkan di Pengaturan → API Keys, \
                 atau pindahkan {} ke Claude",
                task.name()
            ))
        })?;
        let tag = |error: ProviderError| error.on_account(Some(account.id));
        let reply = self
            .client
            .chat(&account.endpoint, request)
            .await
            .map_err(|error| tag(call_failed(&account, error)))?;
        let value = reply
            .json::<Value>()
            .ok()
            .and_then(|json| parse(&json))
            .ok_or_else(|| tag(ProviderError::retryable(not_json(&account))))?;
        let tokens = Tokens {
            prompt: reply.usage.prompt_tokens,
            completion: reply.usage.completion_tokens,
        };
        Ok(Billed::new(value, Provider::CustomLlm, Cost::ZERO).with_tokens(tokens))
    }
}

/// An answer that is not the JSON the step asked for: worth asking again.
fn not_json(account: &CustomLlmAccount) -> String {
    format!(
        "LLM Custom “{}” menjawab bukan JSON yang valid",
        account.label
    )
}

/// A call that failed, in the Operator's words, with the account's name.
fn call_failed(account: &CustomLlmAccount, error: CallError) -> ProviderError {
    let label = &account.label;
    let message = match &error {
        CallError::Unreachable { reason } => {
            format!("LLM Custom “{label}” tidak bisa dihubungi: {reason}")
        }
        CallError::Rejected { reason } => {
            format!("LLM Custom “{label}” menolak API key: {reason}")
        }
        CallError::InvalidResponse { .. } => not_json(account),
        CallError::Refused { reason, .. } => {
            format!("LLM Custom “{label}” gagal menjawab: {reason}")
        }
    };
    error.into_provider_error(message)
}

/// `{"ok": <boolean>}` and nothing else, as the check's schema asks.
fn is_ok_answer(answer: &Value) -> bool {
    answer
        .as_object()
        .is_some_and(|object| object.len() == 1 && object.get("ok").is_some_and(Value::is_boolean))
}

/// The check's chat: a tiny JSON object through a JSON schema.
fn check_request() -> ChatRequest {
    ChatRequest {
        messages: vec![ChatMessage::user(
            r#"Reply with exactly this JSON object and nothing else: {"ok": true}"#,
        )],
        response_format: Some(JsonSchema::new(
            "ok_check",
            json!({
                "type": "object",
                "properties": {"ok": {"type": "boolean"}},
                "required": ["ok"],
                "additionalProperties": false,
            }),
        )),
        max_tokens: Some(CHECK_MAX_TOKENS),
        temperature: Some(0.0),
    }
}
