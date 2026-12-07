//! The Gemini API's Interactions endpoint, shared by the Google image and
//! video adapters: one `POST /v1beta/interactions` per generation,
//! authenticated with the `x-goog-api-key` header, and the mapping of
//! Google's refusals to [`ProviderError`]s. Facts and sources:
//! `docs/research/gemini-media.md`.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::Value;

use crate::keys::{AccountKey, ProviderEndpoints, reason, redact};
use crate::{KeyStore, Media, Provider, ProviderError};

/// The provider's name in errors.
pub(crate) const NAME: &str = Provider::Google.name();

/// The API revision the request and response shapes follow, as Google's
/// image-generation examples send it.
const API_REVISION: &str = "2026-05-20";

/// How long one image interaction may take: a 1K still takes seconds, but
/// the call returns only when the image is made.
const TIMEOUT: Duration = Duration::from_secs(180);

/// A client of the Interactions endpoint.
#[derive(Clone)]
pub(crate) struct Interactions {
    client: reqwest::Client,
    base: String,
    keys: Arc<dyn KeyStore>,
}

impl std::fmt::Debug for Interactions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Interactions")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl Interactions {
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self::with_timeout(endpoints, keys, TIMEOUT)
    }

    /// A client whose calls may each take up to `timeout`: a Motion Clip
    /// takes longer to make than a still.
    pub fn with_timeout(
        endpoints: &ProviderEndpoints,
        keys: Arc<dyn KeyStore>,
        timeout: Duration,
    ) -> Self {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base: endpoints.google.trim_end_matches('/').to_owned(),
            keys,
        }
    }

    /// The active Google account's key, read once per generation: every
    /// request of the generation uses it, and its errors name its account.
    pub async fn key(&self) -> Result<AccountKey, ProviderError> {
        self.keys
            .account_key(Provider::Google)
            .await?
            .ok_or_else(|| ProviderError::fatal(format!("no {NAME} API key is saved")))
    }

    /// Runs one interaction with `body` and `key`, and returns its answer.
    pub async fn create(
        &self,
        key: &AccountKey,
        body: &Value,
    ) -> Result<Interaction, ProviderError> {
        self.post_interaction(&key.key, body)
            .await
            .map_err(|error| key.tag(error))
    }

    async fn post_interaction(
        &self,
        key: &str,
        body: &Value,
    ) -> Result<Interaction, ProviderError> {
        let response = self
            .client
            .post(format!("{}/v1beta/interactions", self.base))
            .header("x-goog-api-key", key)
            .header("Api-Revision", API_REVISION)
            .json(body)
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            let json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            return Err(refusal(status, &json, key));
        }
        serde_json::from_str(&text).map_err(|_| {
            ProviderError::retryable(format!("{NAME} answered with an unexpected body"))
        })
    }

    /// The generated file a `uri` names (`.../v1beta/files/{id}` or
    /// `.../files/{id}:download?alt=media`): polled every `interval` with
    /// `files.get` until it is `ACTIVE`, then downloaded. Both calls go to
    /// the configured Gemini API base with the key in the header, whatever
    /// host the `uri` names, so the key never leaves for another host or
    /// shows up in a URL. A file that fails processing, or isn't ready by
    /// `deadline`, is a retryable error: the next attempt asks again.
    pub async fn download_file(
        &self,
        key: &AccountKey,
        uri: &str,
        interval: Duration,
        deadline: Duration,
    ) -> Result<Vec<u8>, ProviderError> {
        self.fetch_file(&key.key, uri, interval, deadline)
            .await
            .map_err(|error| key.tag(error))
    }

    async fn fetch_file(
        &self,
        key: &str,
        uri: &str,
        interval: Duration,
        deadline: Duration,
    ) -> Result<Vec<u8>, ProviderError> {
        let id = file_id(uri).ok_or_else(|| {
            ProviderError::retryable(format!("{NAME} answered with an unreadable file uri"))
        })?;
        let started = tokio::time::Instant::now();
        loop {
            let file: File = self
                .get(&format!("{}/v1beta/files/{id}", self.base), key)
                .await
                .and_then(|response| {
                    serde_json::from_slice(&response).map_err(|_| {
                        ProviderError::retryable(format!("{NAME} answered with an unexpected file"))
                    })
                })?;
            match file.state.as_deref() {
                Some("ACTIVE") => break,
                Some("FAILED") => {
                    let mut message = format!("{NAME}: the generated file failed processing");
                    if let Some(error) = file.error.filter(|error| !error.message.is_empty()) {
                        message = format!("{message}: {}", error.message);
                    }
                    return Err(ProviderError::retryable(message));
                }
                _ => {}
            }
            if started.elapsed() + interval > deadline {
                return Err(ProviderError::retryable(format!(
                    "{NAME}: the generated file was not ready in time"
                )));
            }
            tokio::time::sleep(interval).await;
        }
        self.get(
            &format!("{}/v1beta/files/{id}:download?alt=media", self.base),
            key,
        )
        .await
    }

    /// The body of a `GET` to `url`, authenticated with `key`.
    async fn get(&self, url: &str, key: &str) -> Result<Vec<u8>, ProviderError> {
        let response = self
            .client
            .get(url)
            .header("x-goog-api-key", key)
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|error| request_failed(&error))?;
        if !status.is_success() {
            let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            return Err(refusal(status, &json, key));
        }
        Ok(bytes.to_vec())
    }
}

/// The file id in a Files API `uri`: the path segment after `files/`, up
/// to any `:download` or query. The docs' examples disagree on the uri's
/// form, so both are read.
fn file_id(uri: &str) -> Option<&str> {
    let (_, rest) = uri.split_once("files/")?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(rest.len());
    let id = &rest[..end];
    (!id.is_empty()).then_some(id)
}

/// A Files API resource; only the fields used here.
#[derive(Debug, Deserialize)]
struct File {
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    error: Option<FileError>,
}

#[derive(Debug, Deserialize)]
struct FileError {
    #[serde(default)]
    message: String,
}

/// Words in a 429's message that mean the account's money ran out, not a
/// rate limit.
const CREDIT_WORDS: [&str; 4] = ["spend cap", "billing", "prepay", "credit"];

/// Words in a 429's message that mean the key is on the Free Tier, which
/// has 0 quota for every image and video model: no retry can succeed until
/// the Operator upgrades the tier, so it is out of credit too.
const FREE_TIER_WORDS: [&str; 2] = ["free tier", "limit: 0"];

/// Google's page for upgrading the tier, which its own Free Tier message
/// usually names.
const UPGRADE_PAGE: &str = "https://ai.dev/rate-limit";

/// Appended to Google's own message when the Free Tier refuses: with the
/// page, unless the message already names it.
fn upgrade_hint(message: &str) -> String {
    if message.contains(UPGRADE_PAGE) {
        "Upgrade tier Google (perlu billing aktif).".to_owned()
    } else {
        format!("Upgrade tier Google di {UPGRADE_PAGE} (perlu billing aktif).")
    }
}

/// Google's refusal with `status` and error `body`:
///
/// - out of credit ([`out_of_credit`]): 402 or the `payment_required`
///   code (a depleted prepaid balance), a 429 whose message says spend
///   cap, billing, prepay or credit, and a 429 whose message says free tier
///   or limit: 0 (the Free Tier, passed on with [`upgrade_hint`]);
/// - retryable: every other 429 (Google's standard error format reports
///   every 429, rate limits included, as `RESOURCE_EXHAUSTED`), and
///   outages;
/// - fatal: anything else (401 bad key, 403 no permission, 400 invalid
///   request).
fn refusal(status: StatusCode, body: &Value, key: &str) -> ProviderError {
    let reason = redact(&reason(status, body), key);
    let code = |pointer: &str| {
        body.pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
    };
    let payment_required = [code("/error/code"), code("/error/status")]
        .iter()
        .flatten()
        .any(|code| code == "payment_required");
    let message = body
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    let too_many = status == StatusCode::TOO_MANY_REQUESTS;
    if too_many && FREE_TIER_WORDS.iter().any(|word| message.contains(word)) {
        return out_of_credit(&format!("{reason} {}", upgrade_hint(&reason)));
    }
    let spent = too_many && CREDIT_WORDS.iter().any(|word| message.contains(word));
    if status == StatusCode::PAYMENT_REQUIRED || payment_required || spent {
        return out_of_credit(&reason);
    }
    ProviderError::from_status(status, format!("{NAME}: {reason}"))
}

/// Google refused for lack of credit: fatal, because retrying cannot
/// succeed until the Operator tops up or activates another account. The
/// one place a Google out-of-credit error is made; the pipeline names the
/// provider and account ("Kredit habis").
fn out_of_credit(reason: &str) -> ProviderError {
    ProviderError::out_of_credit(Provider::Google, format!("{NAME}: {reason}"))
}

fn request_failed(error: &reqwest::Error) -> ProviderError {
    let reason = if error.is_timeout() {
        format!("{NAME} did not answer in time")
    } else if error.is_connect() {
        format!("could not connect to {NAME}")
    } else {
        format!("the request to {NAME} failed")
    };
    ProviderError::retryable(reason)
}

/// An `image` input part: `media` inline as base64.
pub(crate) fn image_part(media: &Media) -> Value {
    serde_json::json!({
        "type": "image",
        "mime_type": mime_type(media.extension),
        "data": base64::engine::general_purpose::STANDARD.encode(&media.bytes),
    })
}

fn mime_type(extension: &str) -> &'static str {
    match extension {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    }
}

/// An interaction's answer; only the fields used here. The response holds
/// only model-generated steps.
#[derive(Debug, Deserialize)]
pub(crate) struct Interaction {
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Debug, Deserialize)]
struct Step {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    content: Vec<Block>,
}

#[derive(Debug, Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    mime_type: Option<String>,
    #[serde(default)]
    data: Option<String>,
    #[serde(default)]
    uri: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

/// A generated file, decoded.
#[derive(Debug)]
pub(crate) struct Output {
    pub bytes: Vec<u8>,
    pub mime_type: Option<String>,
}

/// How a generated file came back.
#[derive(Debug)]
pub(crate) enum Delivered {
    /// Inline as base64, decoded.
    Inline(Output),
    /// By `uri` (`delivery: "uri"`), to fetch with
    /// [`Interactions::download_file`].
    Uri {
        uri: String,
        mime_type: Option<String>,
    },
}

impl Interaction {
    /// The first inline block of `kind` (`image`, `video`) in the
    /// `model_output` steps, decoded. Thought steps' drafts are skipped.
    pub fn output(&self, kind: &str) -> Result<Option<Output>, ProviderError> {
        let Some(block) = self
            .model_output()
            .find(|block| block.kind == kind && block.data.is_some())
        else {
            return Ok(None);
        };
        Self::decode(block, kind).map(Some)
    }

    /// The first block of `kind` in the `model_output` steps, inline or by
    /// `uri`.
    pub fn delivered(&self, kind: &str) -> Result<Option<Delivered>, ProviderError> {
        let Some(block) = self
            .model_output()
            .find(|block| block.kind == kind && (block.data.is_some() || block.uri.is_some()))
        else {
            return Ok(None);
        };
        match (&block.data, &block.uri) {
            (None, Some(uri)) => Ok(Some(Delivered::Uri {
                uri: uri.clone(),
                mime_type: block.mime_type.clone(),
            })),
            _ => Self::decode(block, kind).map(|output| Some(Delivered::Inline(output))),
        }
    }

    fn decode(block: &Block, kind: &str) -> Result<Output, ProviderError> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(block.data.as_deref().unwrap_or_default())
            .map_err(|_| {
                ProviderError::retryable(format!(
                    "{NAME} answered with a {kind} that is not base64"
                ))
            })?;
        Ok(Output {
            bytes,
            mime_type: block.mime_type.clone(),
        })
    }

    /// The error for an answer without a `kind` (`image`, `video`):
    /// retryable, quoting what the model said instead.
    pub fn missing(&self, kind: &str) -> ProviderError {
        let said = self.text();
        ProviderError::retryable(if said.is_empty() {
            format!("{NAME}: the interaction returned no {kind}")
        } else {
            format!("{NAME}: the interaction returned no {kind}: {said}")
        })
    }

    /// What the model said instead, for an error message.
    fn text(&self) -> String {
        self.model_output()
            .filter_map(|block| block.text.as_deref())
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_owned()
    }

    fn model_output(&self) -> impl Iterator<Item = &Block> {
        self.steps
            .iter()
            .filter(|step| step.kind == "model_output")
            .flat_map(|step| &step.content)
    }
}
