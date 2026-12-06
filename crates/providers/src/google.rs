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

use crate::keys::{ProviderEndpoints, reason, redact};
use crate::{KeyStore, Media, Provider, ProviderError};

/// The provider's name in errors.
pub(crate) const NAME: &str = "Google Gemini";

/// The API revision the request and response shapes follow, as Google's
/// image-generation examples send it.
const API_REVISION: &str = "2026-05-20";

/// How long one interaction may take: a 1K still takes seconds, but the
/// call returns only when the image is made.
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
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base: endpoints.google.trim_end_matches('/').to_owned(),
            keys,
        }
    }

    /// Runs one interaction with `body` and returns its answer.
    pub async fn create(&self, body: &Value) -> Result<Interaction, ProviderError> {
        let key = self
            .keys
            .api_key(Provider::Google)
            .await?
            .ok_or_else(|| ProviderError::fatal(format!("no {NAME} API key is saved")))?;
        let response = self
            .client
            .post(format!("{}/v1beta/interactions", self.base))
            .header("x-goog-api-key", &key)
            .header("Api-Revision", API_REVISION)
            .json(body)
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            let json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            return Err(refusal(status, &json, &key));
        }
        serde_json::from_str(&text).map_err(|_| {
            ProviderError::retryable(format!("{NAME} answered with an unexpected body"))
        })
    }
}

/// Google's refusal with `status` and error `body`: out of credit (a
/// depleted prepaid balance, 402 `payment_required`, or a spend cap, 429
/// `RESOURCE_EXHAUSTED`) is [`out_of_credit`]; other rate limits (the
/// per-minute `rate_limit_exceeded`, the daily `quota_exceeded`) and
/// outages are retryable; anything else (401 bad key, 403 no permission,
/// 400 invalid request) is fatal.
fn refusal(status: StatusCode, body: &Value, key: &str) -> ProviderError {
    let reason = redact(&reason(status, body), key);
    let code = |pointer: &str| {
        body.pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
    };
    let codes = [code("/error/code"), code("/error/status")];
    let has_code = |wanted: &str| codes.iter().flatten().any(|code| code == wanted);
    let spend_cap = status == StatusCode::TOO_MANY_REQUESTS && has_code("resource_exhausted");
    if status == StatusCode::PAYMENT_REQUIRED || has_code("payment_required") || spend_cap {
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
    text: Option<String>,
}

/// A generated file, decoded.
#[derive(Debug)]
pub(crate) struct Output {
    pub bytes: Vec<u8>,
    pub mime_type: Option<String>,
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
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(block.data.as_deref().unwrap_or_default())
            .map_err(|_| {
                ProviderError::retryable(format!(
                    "{NAME} answered with a {kind} that is not base64"
                ))
            })?;
        Ok(Some(Output {
            bytes,
            mime_type: block.mime_type.clone(),
        }))
    }

    /// What the model said instead, for an error message.
    pub fn text(&self) -> String {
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
