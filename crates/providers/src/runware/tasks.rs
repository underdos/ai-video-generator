//! One Runware task run to its result, shared by the image and video
//! adapters. Every task that runs is billed, so a task is never sent twice
//! under two `taskUUID`s ("Recovering a long task", task-polling.md):
//!
//! - a submit that gets no answer (the connection dropped or timed out) is
//!   polled by the `taskUUID` it was sent with;
//! - a submit refused by an outage (5xx) may have arrived: the task stays
//!   remembered, and the retry looks it up. Only a clear refusal (4xx)
//!   forgets it;
//! - a task not ready by the polling deadline fails retryably, and the
//!   retry of the same request polls the same `taskUUID` again;
//! - only when Runware says it has no such task (`taskNotFound`), the same
//!   task is sent again with the same `taskUUID`, which Runware refuses
//!   with `conflictTaskUUID` when the first one did arrive.
//!
//! The tasks are remembered in memory, by a fingerprint of the request,
//! until the adapter has the result in hand ([`Tasks::done`]) or the task
//! is over. A worker restart forgets them.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{Failure, NAME, Runware, TaskResult, UPSTREAM_CODES};
use crate::ProviderError;
use crate::keys::AccountKey;

/// A remembered task is dropped after this long (its Production was
/// deleted or never retried); Runware keeps results for 7 days.
const FORGET_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// How often and how long a task is polled.
#[derive(Debug, Clone, Copy)]
pub struct Polling {
    pub interval: Duration,
    /// How long one attempt polls before it fails retryably.
    pub deadline: Duration,
}

/// A task sent to Runware and not yet done with.
#[derive(Clone)]
struct Sent {
    /// The key it was sent with: its task belongs to that account.
    key: AccountKey,
    /// The task as sent, `taskUUID` included.
    task: Value,
    task_uuid: String,
    at: Instant,
}

impl Sent {
    /// The answer to a `deliveryMethod: sync` submit is the result itself,
    /// unless it is still `processing`.
    fn is_sync(&self) -> bool {
        self.task.get("deliveryMethod").and_then(Value::as_str) == Some("sync")
    }
}

/// Why an attempt stopped, and whether its task is over: a task that is
/// over is forgotten, so the retry sends a new one.
struct Stop {
    error: ProviderError,
    over: bool,
}

/// Runware tasks of one adapter, each run to its result without being
/// billed twice.
#[derive(Clone)]
pub struct Tasks {
    runware: Runware,
    polling: Polling,
    /// What one task makes, in errors: "still", "Motion Clip".
    what: &'static str,
    /// Tasks sent and not yet done with, by [`fingerprint`] of the task.
    sent: Arc<Mutex<HashMap<u64, Sent>>>,
}

impl std::fmt::Debug for Tasks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tasks")
            .field("runware", &self.runware)
            .field("polling", &self.polling)
            .field("what", &self.what)
            .finish_non_exhaustive()
    }
}

/// A task's result. Its task stays remembered until [`Tasks::done`], so a
/// failure to read the result is retried by polling the same task.
#[derive(Debug)]
pub struct Finished {
    /// The key the task was sent with; errors name its account.
    pub key: AccountKey,
    pub result: TaskResult,
    fingerprint: u64,
}

impl Tasks {
    pub fn new(runware: Runware, polling: Polling, what: &'static str) -> Self {
        Self {
            runware,
            polling,
            what,
            sent: Arc::default(),
        }
    }

    /// Polls every `interval`, giving an attempt up after `deadline`.
    #[must_use]
    pub fn with_polling(self, interval: Duration, deadline: Duration) -> Self {
        Self {
            polling: Polling { interval, deadline },
            ..self
        }
    }

    /// Runs `task` (a JSON object with its `taskType`, without a
    /// `taskUUID`) to its result. The same task asked for again after a
    /// failed attempt is looked up, not sent again under a new `taskUUID`.
    pub async fn run(&self, task: Value) -> Result<Finished, ProviderError> {
        let fingerprint = fingerprint(&task);
        let outcome = match self.remembered(fingerprint) {
            Some(sent) => self.finished(&sent).await.map(|result| (sent, result)),
            None => self.send_new(fingerprint, task).await,
        };
        match outcome {
            Ok((sent, result)) => Ok(Finished {
                key: sent.key,
                result,
                fingerprint,
            }),
            Err(stop) => {
                if stop.over {
                    self.forget(fingerprint);
                }
                Err(stop.error)
            }
        }
    }

    /// The result is in hand: the same task asked for again is a new one.
    pub fn done(&self, finished: &Finished) {
        self.forget(finished.fingerprint);
    }

    /// The result's file named by `field` (its URL), downloaded without the
    /// key.
    pub async fn download(
        &self,
        finished: &Finished,
        field: &str,
    ) -> Result<Vec<u8>, ProviderError> {
        let key = &finished.key;
        match finished.result.data.get(field).and_then(Value::as_str) {
            Some(url) => self
                .runware
                .download(url, self.what)
                .await
                .map_err(|error| key.tag(error)),
            None => Err(key.tag(ProviderError::retryable(format!(
                "{NAME} answered without the {}",
                self.what
            )))),
        }
    }

    async fn send_new(
        &self,
        fingerprint: u64,
        mut task: Value,
    ) -> Result<(Sent, TaskResult), Stop> {
        let key = self
            .runware
            .key()
            .await
            .map_err(|error| Stop { error, over: true })?;
        let task_uuid = uuid::Uuid::new_v4().to_string();
        if let Some(fields) = task.as_object_mut() {
            fields.insert("taskUUID".into(), Value::String(task_uuid.clone()));
        }
        let sent = Sent {
            key,
            task,
            task_uuid,
            at: Instant::now(),
        };
        self.remember(fingerprint, sent.clone());
        if let Some(result) = self.submit(&sent).await? {
            return Ok((sent, result));
        }
        let result = self.finished(&sent).await?;
        Ok((sent, result))
    }

    /// Sends the task: its result when the answer is one, `None` when the
    /// task is to be polled. A submit with no answer may have arrived, and
    /// one Runware already has (`conflictTaskUUID`) is running: both are
    /// polled.
    async fn submit(&self, sent: &Sent) -> Result<Option<TaskResult>, Stop> {
        match self.runware.send(&sent.key, sent.task.clone()).await {
            Ok(result) if sent.is_sync() && !result.is_processing() => Ok(Some(result)),
            Ok(_) | Err(Failure::NoAnswer(_)) => Ok(None),
            Err(failure) if failure.code() == Some("conflictTaskUUID") => Ok(None),
            Err(failure) => {
                let over = submit_over(&failure);
                Err(Stop {
                    error: failure.into_error(),
                    over,
                })
            }
        }
    }

    /// The task once it is no longer processing. Past the deadline the
    /// attempt fails retryably and the task stays remembered.
    async fn finished(&self, sent: &Sent) -> Result<TaskResult, Stop> {
        let started = Instant::now();
        let mut sent_again = false;
        loop {
            tokio::time::sleep(self.polling.interval).await;
            match self.runware.poll(&sent.key, &sent.task_uuid).await {
                Ok(result) if result.is_processing() => {}
                Ok(result) => return Ok(result),
                // Runware has no such task: the submit never arrived. The
                // same taskUUID again runs it, or is refused if it did.
                Err(failure) if failure.code() == Some("taskNotFound") && !sent_again => {
                    sent_again = true;
                    if let Some(result) = self.submit(sent).await? {
                        return Ok(result);
                    }
                }
                Err(failure) => {
                    let over = poll_over(&failure);
                    return Err(Stop {
                        error: failure.into_error(),
                        over,
                    });
                }
            }
            if started.elapsed() >= self.polling.deadline {
                return Err(Stop {
                    error: sent.key.tag(ProviderError::retryable(format!(
                        "{NAME}: the {} was not ready after {} s; it is looked up again on the retry",
                        self.what,
                        self.polling.deadline.as_secs()
                    ))),
                    over: false,
                });
            }
        }
    }

    fn remembered(&self, fingerprint: u64) -> Option<Sent> {
        self.sent.lock().ok()?.get(&fingerprint).cloned()
    }

    fn remember(&self, fingerprint: u64, sent: Sent) {
        if let Ok(mut tasks) = self.sent.lock() {
            tasks.retain(|_, task| task.at.elapsed() < FORGET_AFTER);
            tasks.insert(fingerprint, sent);
        }
    }

    fn forget(&self, fingerprint: u64) {
        if let Ok(mut tasks) = self.sent.lock() {
            tasks.remove(&fingerprint);
        }
    }
}

/// Identifies a task across attempts: everything it asks for.
fn fingerprint(task: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    task.to_string().hash(&mut hasher);
    hasher.finish()
}

/// Whether a refused submit is over, so the retry sends a new task: a
/// clear refusal (4xx: bad request, key, balance, a full queue that
/// rejected it before it entered) is; an outage (5xx) is ambiguous, as
/// Runware may already have the task, and the retry looks it up.
fn submit_over(failure: &Failure) -> bool {
    match failure {
        Failure::NoAnswer(_) => false,
        Failure::Failed { .. } => true,
        Failure::Refused { status, .. } => status.is_client_error(),
    }
}

/// Whether a failed poll ended the task, so the retry sends a new one: the
/// task failed, Runware refused for good, or the upstream provider gave
/// up. A poll that got no answer, or was turned away for load, leaves the
/// task to be polled again.
fn poll_over(failure: &Failure) -> bool {
    match failure {
        Failure::NoAnswer(_) => false,
        Failure::Failed { .. } => true,
        Failure::Refused { error, code, .. } => {
            !error.retryable || UPSTREAM_CODES.contains(&code.as_str())
        }
    }
}
