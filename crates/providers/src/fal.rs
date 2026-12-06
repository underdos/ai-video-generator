//! The fal.ai queue, shared by the image and video adapters. fal.ai runs
//! every generation as an async job: submit (`POST {queue}/{model}`), poll
//! the returned status URL until the job is `COMPLETED`, fetch the result
//! from the response URL, then download the file it names.

use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::keys::{ProviderEndpoints, reason, redact};
use crate::{KeyStore, Provider, ProviderError};

/// How long one HTTP call to fal.ai may take.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A client of the fal.ai queue.
#[derive(Clone)]
pub(crate) struct FalQueue {
    client: reqwest::Client,
    queue: String,
    keys: Arc<dyn KeyStore>,
    poll_interval: Duration,
    deadline: Duration,
}

impl std::fmt::Debug for FalQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FalQueue")
            .field("queue", &self.queue)
            .finish_non_exhaustive()
    }
}

impl FalQueue {
    /// Polls every `poll_interval` and gives a job `deadline`.
    pub fn new(
        endpoints: &ProviderEndpoints,
        keys: Arc<dyn KeyStore>,
        poll_interval: Duration,
        deadline: Duration,
    ) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            queue: endpoints.fal_queue.trim_end_matches('/').to_owned(),
            keys,
            poll_interval,
            deadline,
        }
    }

    pub fn with_polling(mut self, interval: Duration, deadline: Duration) -> Self {
        self.poll_interval = interval;
        self.deadline = deadline;
        self
    }

    /// Runs one job of `model_id` with `body` and returns its result.
    /// `what` names the output in errors (`image`, `video`).
    pub async fn run<T: DeserializeOwned>(
        &self,
        model_id: &str,
        body: &Value,
        what: &str,
    ) -> Result<T, ProviderError> {
        let key = self
            .keys
            .account_key(Provider::Fal)
            .await?
            .ok_or_else(|| ProviderError::fatal("no fal.ai API key is saved"))?;
        if !valid_model_id(model_id) {
            return Err(ProviderError::fatal(format!(
                "fal.ai: {model_id:?} is not a model id"
            )));
        }
        let account = key.account;
        let call = Call { key: key.key };
        self.run_job(&call, model_id, body, what)
            .await
            .map_err(|error| error.on_account(account))
    }

    /// Submits the job, waits for it, and fetches its result.
    async fn run_job<T: DeserializeOwned>(
        &self,
        call: &Call,
        model_id: &str,
        body: &Value,
        what: &str,
    ) -> Result<T, ProviderError> {
        let submitted: Submitted = call
            .json(
                self.client
                    .post(format!("{}/{model_id}", self.queue))
                    .json(body),
            )
            .await?;
        let status_url = self.on_queue(&submitted.status_url)?;
        let response_url = self.on_queue(&submitted.response_url)?;

        let started = tokio::time::Instant::now();
        loop {
            let status: JobStatus = call.json(self.client.get(status_url)).await?;
            match status.status.as_str() {
                "COMPLETED" => break,
                "IN_QUEUE" | "IN_PROGRESS" => {}
                other => {
                    return Err(ProviderError::fatal(format!(
                        "fal.ai: unexpected job status {other:?}"
                    )));
                }
            }
            if started.elapsed() >= self.deadline {
                return Err(ProviderError::retryable(format!(
                    "fal.ai: the {what} was not ready after {} s",
                    self.deadline.as_secs()
                )));
            }
            tokio::time::sleep(self.poll_interval).await;
        }
        call.json(self.client.get(response_url)).await
    }

    /// `url` if it is on the fal.ai queue: the API key is only ever sent
    /// there.
    fn on_queue<'u>(&self, url: &'u str) -> Result<&'u str, ProviderError> {
        if url.starts_with(&format!("{}/", self.queue)) {
            Ok(url)
        } else {
            Err(ProviderError::fatal(
                "fal.ai: the job's status URL is not on the fal.ai queue",
            ))
        }
    }

    /// A finished file, from fal.ai's file storage (no key needed).
    pub async fn download(&self, url: &str, what: &str) -> Result<Vec<u8>, ProviderError> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        if !status.is_success() {
            return Err(classify(
                status,
                format!("fal.ai: downloading the {what} failed"),
            ));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|error| request_failed(&error))?;
        Ok(bytes.to_vec())
    }
}

/// One authenticated call to the queue.
struct Call {
    key: String,
}

impl Call {
    async fn json<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, ProviderError> {
        let response = request
            .header(reqwest::header::AUTHORIZATION, format!("Key {}", self.key))
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if !status.is_success() {
            let json: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let mut reason = reason(status, &json);
            if let Some(message) = json.pointer("/detail/0/msg").and_then(Value::as_str) {
                reason = format!("{reason}: {message}");
            }
            return Err(classify(
                status,
                format!("fal.ai: {}", redact(&reason, &self.key)),
            ));
        }
        serde_json::from_str(&body)
            .map_err(|_| ProviderError::retryable("fal.ai answered with an unexpected body"))
    }
}

/// A rate limit, timeout, or outage is worth retrying; anything else the
/// provider refused is not. A 403 for an exhausted balance or a locked
/// user is out of credit.
fn classify(status: StatusCode, message: String) -> ProviderError {
    if status == StatusCode::FORBIDDEN
        && (message.contains("Exhausted balance") || message.contains("User is locked"))
    {
        return ProviderError::out_of_credit(Provider::Fal, message);
    }
    ProviderError::from_status(status, message)
}

fn request_failed(error: &reqwest::Error) -> ProviderError {
    let reason = if error.is_timeout() {
        "fal.ai did not answer in time"
    } else if error.is_connect() {
        "could not connect to fal.ai"
    } else {
        "the request to fal.ai failed"
    };
    ProviderError::retryable(reason)
}

/// `media` inline as a `data:` URI, the way fal.ai takes an input image.
pub(crate) fn data_uri(media: &crate::Media) -> String {
    use base64::Engine as _;
    let mime = match media.extension {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    };
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&media.bytes)
    )
}

/// Lower-case letters, digits, `-`, `_`, `.`, and `/` between segments.
fn valid_model_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('/').all(|segment| {
            !segment.is_empty()
                && segment != ".."
                && segment.chars().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.')
                })
        })
}

/// `POST {queue}/{model}`; only the fields used here.
#[derive(Debug, Deserialize)]
struct Submitted {
    status_url: String,
    response_url: String,
}

#[derive(Debug, Deserialize)]
struct JobStatus {
    status: String,
}
