//! Runware's REST API, shared by the Runware image and video adapters: one
//! `POST {base}` per task, with a one-task JSON array and a bearer key, and
//! the mapping of Runware's refusals to [`ProviderError`]s. Facts and
//! sources: `docs/research/rewind-runware.md` §2.

use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{HeaderMap, RETRY_AFTER};
use serde_json::Value;

use crate::keys::{AccountKey, ProviderEndpoints, reason, redact};
use crate::{Cost, KeyStore, Provider, ProviderError};

mod tasks;

pub use tasks::{Finished, Polling, Tasks};

/// The provider's name in errors.
const NAME: &str = Provider::Runware.name();

/// How long one task may take: a still comes back in the same call.
const TIMEOUT: Duration = Duration::from_secs(180);

/// Error codes of the upstream provider's timeout or throttling: the task
/// itself is over, and a new one is worth trying.
const UPSTREAM_CODES: [&str; 2] = ["timeoutProvider", "providerRateLimitExceeded"];

/// Error codes of Runware's own load: the request was turned away, and is
/// worth trying again.
const LOAD_CODES: [&str; 2] = ["serviceOverloaded", "inferenceRateLimitExceeded"];

/// A client of Runware's REST API.
#[derive(Clone)]
pub struct Runware {
    client: reqwest::Client,
    base: String,
    keys: Arc<dyn KeyStore>,
}

impl std::fmt::Debug for Runware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runware")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

/// What one task returned.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskResult {
    /// The task's `data[0]` object.
    pub data: Value,
    /// The `taskUUID` the task was sent under: a lost answer is looked up
    /// again by it, never sent again.
    pub task_uuid: String,
    /// What Runware charged for it (`cost`, asked for with `includeCost`),
    /// when the answer says.
    pub cost: Option<Cost>,
}

impl Runware {
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self::with_timeout(endpoints, keys, TIMEOUT)
    }

    /// A client whose calls may each take up to `timeout`.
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
            base: endpoints.runware.trim_end_matches('/').to_owned(),
            keys,
        }
    }

    /// The active Runware account's key, read once per generation: every
    /// request of the generation uses it, and its errors name its account.
    pub async fn key(&self) -> Result<AccountKey, ProviderError> {
        self.keys
            .account_key(Provider::Runware)
            .await?
            .ok_or_else(|| ProviderError::fatal(format!("no {NAME} API key is saved")))
    }

    /// Runs `task` (a JSON object with its `taskType`) with `key`, alone in
    /// its request. It gets a fresh `taskUUID` unless it names one, and
    /// `includeCost: true`.
    pub async fn run(&self, key: &AccountKey, task: Value) -> Result<TaskResult, ProviderError> {
        self.send(key, task).await.map_err(Failure::into_error)
    }

    /// [`Runware::run`], telling a refusal apart from a request that got no
    /// answer: an async task whose answer was lost may be running, so it is
    /// looked up by its `taskUUID`, never sent again under a new one.
    pub async fn send(&self, key: &AccountKey, mut task: Value) -> Result<TaskResult, Failure> {
        let task_uuid = match task.get("taskUUID").and_then(Value::as_str) {
            Some(uuid) => uuid.to_owned(),
            None => uuid::Uuid::new_v4().to_string(),
        };
        if let Some(fields) = task.as_object_mut() {
            fields.insert("taskUUID".into(), Value::String(task_uuid.clone()));
            fields.insert("includeCost".into(), Value::Bool(true));
        }
        let data = self
            .post(&key.key, &task)
            .await
            .map_err(|failure| failure.tag(key))?;
        Ok(TaskResult::new(data, task_uuid))
    }

    /// The task `task_uuid` as Runware has it now (`getResponse`): its
    /// result, or `status: "processing"` while it runs. The poll itself
    /// costs nothing, so it carries no `includeCost`; the result's `cost`
    /// is the task's.
    pub async fn response(
        &self,
        key: &AccountKey,
        task_uuid: &str,
    ) -> Result<TaskResult, ProviderError> {
        self.poll(key, task_uuid).await.map_err(Failure::into_error)
    }

    /// [`Runware::response`], with the refusal's code kept (`taskNotFound`).
    pub async fn poll(&self, key: &AccountKey, task_uuid: &str) -> Result<TaskResult, Failure> {
        let task = serde_json::json!({ "taskType": "getResponse", "taskUUID": task_uuid });
        let data = self
            .post(&key.key, &task)
            .await
            .map_err(|failure| failure.tag(key))?;
        Ok(TaskResult::new(data, task_uuid.to_owned()))
    }

    /// A finished file at `url` (Runware's media storage), downloaded
    /// without the key. `what` names it in errors.
    pub async fn download(&self, url: &str, what: &str) -> Result<Vec<u8>, ProviderError> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        if !status.is_success() {
            return Err(ProviderError::from_status(
                status,
                format!("{NAME}: downloading the {what} failed ({status})"),
            ));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|error| request_failed(&error))?;
        Ok(bytes.to_vec())
    }

    async fn post(&self, key: &str, task: &Value) -> Result<Value, Failure> {
        let response = self
            .client
            .post(&self.base)
            .bearer_auth(key)
            .json(&[task])
            .send()
            .await
            .map_err(|error| Failure::NoAnswer(request_failed(&error)))?;
        let status = response.status();
        let wait = retry_after_header(response.headers());
        let text = response
            .text()
            .await
            .map_err(|error| Failure::NoAnswer(request_failed(&error)))?;
        let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let code = error_code(&body).to_owned();
        if !status.is_success() {
            return Err(Failure::Refused {
                error: refusal(status, wait, &body, key),
                code,
                status,
            });
        }
        match body.pointer("/data/0") {
            Some(data) => Ok(data.clone()),
            // A failed task can come back beside a 200 when a request holds
            // several, and a failed async task comes back that way from
            // `getResponse`; read it as a refusal.
            None if body.pointer("/errors/0").is_some() => Err(Failure::Failed {
                error: refusal(StatusCode::BAD_REQUEST, wait, &body, key),
                code,
            }),
            // An answer that is no answer: whatever Runware did with the
            // task is unknown.
            None => Err(Failure::NoAnswer(ProviderError::retryable(format!(
                "{NAME} answered with an unexpected body"
            )))),
        }
    }
}

impl TaskResult {
    fn new(data: Value, task_uuid: String) -> Self {
        let cost = data.get("cost").and_then(Value::as_f64).map(dollars);
        Self {
            data,
            task_uuid,
            cost,
        }
    }

    /// Runware is still making the task's result (`status: "processing"`).
    pub fn is_processing(&self) -> bool {
        self.data.get("status").and_then(Value::as_str) == Some("processing")
    }
}

/// Why a request to Runware returned no task result.
#[derive(Debug, Clone)]
pub enum Failure {
    /// No answer arrived: the connection dropped, timed out, or the answer
    /// was unreadable. Runware may have the task.
    NoAnswer(ProviderError),
    /// Runware refused the request with `status`; `code` is its
    /// `errors[0].code` (empty when the body names none).
    Refused {
        error: ProviderError,
        code: String,
        status: StatusCode,
    },
    /// Runware answered, and the task itself failed: a 200 whose body holds
    /// only `errors`, as `getResponse` reports a generation that failed.
    Failed { error: ProviderError, code: String },
}

impl Failure {
    pub fn into_error(self) -> ProviderError {
        match self {
            Self::NoAnswer(error) | Self::Refused { error, .. } | Self::Failed { error, .. } => {
                error
            }
        }
    }

    /// The refusal's error code, if Runware answered with one.
    pub fn code(&self) -> Option<&str> {
        match self {
            Self::NoAnswer(_) => None,
            Self::Refused { code, .. } | Self::Failed { code, .. } => Some(code),
        }
    }

    fn tag(self, key: &AccountKey) -> Self {
        match self {
            Self::NoAnswer(error) => Self::NoAnswer(key.tag(error)),
            Self::Refused {
                error,
                code,
                status,
            } => Self::Refused {
                error: key.tag(error),
                code,
                status,
            },
            Self::Failed { error, code } => Self::Failed {
                error: key.tag(error),
                code,
            },
        }
    }
}

/// The code of Runware's first error in `body`, or "".
fn error_code(body: &Value) -> &str {
    body.pointer("/errors/0/code")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// `dollars` as Runware reports a cost, in micros.
fn dollars(dollars: f64) -> Cost {
    #[allow(clippy::cast_possible_truncation)]
    Cost::from_micros((dollars * 1_000_000.0).round() as i64)
}

/// The `Retry-After` header in seconds, when present.
fn retry_after_header(headers: &HeaderMap) -> Option<Duration> {
    headers
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
}

/// Runware's refusal with `status` and error `body`
/// (`{"errors": [{code, message, retryAfter, ...}]}`):
///
/// - out of credit ([`out_of_credit`]): 402 "Your account balance is
///   insufficient." The raw `code` is not documented, so the status
///   decides;
/// - retryable: 429 (a full model queue or the organization's rate limit,
///   after the wait in `retryAfter` or `Retry-After`), outages, and an
///   upstream provider's timeout or throttling whatever the status;
/// - fatal: anything else (401 bad key, 403 no permission, 400 invalid
///   request, a 429 for a request too large for the rate limit).
fn refusal(
    status: StatusCode,
    header_wait: Option<Duration>,
    body: &Value,
    key: &str,
) -> ProviderError {
    let message = format!("{NAME}: {}", redact(&reason(status, body), key));
    if status == StatusCode::PAYMENT_REQUIRED {
        return out_of_credit(message);
    }
    let code = error_code(body);
    if code == "inferenceRateLimitRequestTooLarge" {
        return ProviderError::fatal(message);
    }
    let error = if UPSTREAM_CODES.contains(&code) || LOAD_CODES.contains(&code) {
        ProviderError::retryable(message)
    } else {
        ProviderError::from_status(status, message)
    };
    if !error.retryable {
        return error;
    }
    let body_wait = body
        .pointer("/errors/0/retryAfter")
        .and_then(Value::as_u64)
        .map(Duration::from_secs);
    error.after(body_wait.or(header_wait))
}

/// Runware refused for lack of balance: fatal, because retrying cannot
/// succeed until the Operator tops up or activates another account. The
/// one place a Runware out-of-credit error is made; the pipeline names the
/// provider and account ("Kredit habis").
fn out_of_credit(message: String) -> ProviderError {
    ProviderError::out_of_credit(Provider::Runware, message)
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
