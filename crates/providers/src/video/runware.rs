//! The Runware video adapter: Seedance 1.0 Pro Fast at 720p and Kling 2.5
//! Turbo Standard, one `videoInference` task per Motion Clip on the shared
//! client ([`crate::runware::Runware`]). The Scene's still is the clip's
//! first frame (`inputs.frameImages`, exactly one).
//!
//! Delivery is async: the submit only acknowledges the task, and the clip
//! is polled with `getResponse` by its `taskUUID` every 5 s, for up to 10
//! minutes, then downloaded from its `videoURL`. Every task that runs is
//! billed, so a clip is never sent twice under two `taskUUID`s:
//!
//! - a submit that gets no answer (the connection dropped or timed out) is
//!   polled by the `taskUUID` it was sent with;
//! - a clip not ready after 10 minutes fails retryably, and the retry of
//!   the same clip polls the same `taskUUID` again. The adapter remembers
//!   each clip's task until it is downloaded or has failed;
//! - only when Runware says it has no such task (`taskNotFound`), the same
//!   task is sent again with the same `taskUUID`, which Runware refuses
//!   with `conflictTaskUUID` when the first one did arrive ("Recovering a
//!   long task", task-polling.md).
//!
//! The ledger records the `cost` Runware reports (`includeCost`); when the
//! answer has none, and for every estimate, the adapter's list prices. AIRs,
//! sizes, lengths and prices were read from each model's `schema.json` on
//! 2026-12-07 (`docs/research/rewind-runware.md` §2.9).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{VideoGenerator, VideoRequest};
use crate::fal::data_uri;
use crate::keys::{AccountKey, ProviderEndpoints};
use crate::runware::{Failure, Runware, TaskResult};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The provider's name in errors.
const NAME: &str = Provider::Runware.name();

/// The clip lengths a model makes.
#[derive(Debug, Clone, Copy)]
enum Lengths {
    /// Any length from `shortest` to `longest` tenths of a second
    /// (`duration` is a number): the clip is asked for at the requested
    /// length rounded up to a whole second, within those bounds.
    Range { shortest: u32, longest: u32 },
    /// Only these whole seconds, shortest first (`duration` is an enum).
    Steps(&'static [u32]),
}

/// A Runware video model a Niche can choose.
#[derive(Debug, Clone, Copy)]
struct Model {
    /// The model's AIR, as a Niche's `runware:` id names it.
    air: &'static str,
    lengths: Lengths,
    /// The list price of one second of clip, in micros.
    per_second: i64,
    /// The output size the task asks for, when the model takes one.
    size: Option<(u32, u32)>,
}

/// The Runware video models a Niche can choose.
const MODELS: [Model; 2] = [
    // `bytedance-seedance-1-0-pro-fast`: AIR `bytedance:2@2`; `duration` a
    // number from 1.2 to 12 s; 9:16 at 720p is exactly 704×1248 (the
    // schema's size table); "9:16 · 720p" costs amount 0.02059 per second
    // ("$0.0206 per second").
    Model {
        air: "bytedance:2@2",
        lengths: Lengths::Range {
            shortest: 12,
            longest: 120,
        },
        per_second: 20_590,
        size: Some((704, 1248)),
    },
    // `klingai-2-5-turbo-standard`: AIR `klingai:6@0`; `duration` 5 or 10;
    // no size fields (the first frame sets the shape); "$0.042 per second".
    Model {
        air: "klingai:6@0",
        lengths: Lengths::Steps(&[5, 10]),
        per_second: 42_000,
        size: None,
    },
];

impl Model {
    /// The clip length asked for to play at least `duration`, in tenths of
    /// a second.
    fn tenths(&self, duration: Duration) -> u32 {
        let whole = duration.as_secs() + u64::from(duration.subsec_nanos() > 0);
        let whole = u32::try_from(whole).unwrap_or(u32::MAX);
        match self.lengths {
            Lengths::Range { shortest, longest } => {
                whole.saturating_mul(10).clamp(shortest, longest)
            }
            Lengths::Steps(steps) => {
                let longest = steps.last().copied().unwrap_or(5);
                steps
                    .iter()
                    .copied()
                    .find(|seconds| *seconds >= whole)
                    .unwrap_or(longest)
                    * 10
            }
        }
    }

    /// The task's `duration`: a whole number of seconds when it is one.
    fn duration(&self, duration: Duration) -> Value {
        let tenths = self.tenths(duration);
        if tenths.is_multiple_of(10) {
            json!(tenths / 10)
        } else {
            json!(f64::from(tenths) / 10.0)
        }
    }

    fn price(&self, duration: Duration) -> Cost {
        Cost::from_micros(self.per_second * i64::from(self.tenths(duration)) / 10)
    }

    fn longest_clip(&self) -> Duration {
        let tenths = match self.lengths {
            Lengths::Range { longest, .. } => longest,
            Lengths::Steps(steps) => steps.last().copied().unwrap_or(5) * 10,
        };
        Duration::from_millis(u64::from(tenths) * 100)
    }
}

fn model(air: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.air == air.trim())
}

/// What a clip of the model `air` playing at least `duration` costs at list
/// price; zero for a model the adapter refuses.
pub(super) fn list_price(air: &str, duration: Duration) -> Cost {
    model(air).map_or(Cost::ZERO, |model| model.price(duration))
}

/// How often and how long a clip is polled.
#[derive(Debug, Clone, Copy)]
struct Polling {
    interval: Duration,
    deadline: Duration,
}

/// Every 5 s, for up to 10 minutes per attempt.
const POLLING: Polling = Polling {
    interval: Duration::from_secs(5),
    deadline: Duration::from_secs(600),
};

/// How long one request may take: a submit and a poll answer at once; a
/// download is a clip of a few MB.
const TIMEOUT: Duration = Duration::from_secs(120);

/// A clip's forgotten task is dropped after this long (its Production
/// was deleted or never retried); Runware keeps results for 7 days.
const FORGET_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// A clip sent to Runware and not yet downloaded.
#[derive(Clone)]
struct Sent {
    /// The key it was sent with: its task belongs to that account.
    key: AccountKey,
    /// The task as sent, `taskUUID` included.
    task: Value,
    task_uuid: String,
    at: Instant,
}

/// The real adapter.
#[derive(Clone)]
pub struct RunwareVideo {
    runware: Runware,
    polling: Polling,
    /// Clips sent and not yet downloaded or failed, by
    /// [`fingerprint`] of their request.
    sent: Arc<Mutex<HashMap<u64, Sent>>>,
}

impl std::fmt::Debug for RunwareVideo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunwareVideo")
            .field("runware", &self.runware)
            .field("polling", &self.polling)
            .finish_non_exhaustive()
    }
}

impl RunwareVideo {
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self::with_timeout(endpoints, keys, TIMEOUT)
    }

    /// An adapter whose requests each give up after `timeout` (tests).
    pub fn with_timeout(
        endpoints: &ProviderEndpoints,
        keys: Arc<dyn KeyStore>,
        timeout: Duration,
    ) -> Self {
        Self {
            runware: Runware::with_timeout(endpoints, keys, timeout),
            polling: POLLING,
            sent: Arc::default(),
        }
    }

    /// Polls every `interval`, giving an attempt up after `deadline`
    /// (tests).
    pub fn with_polling(self, interval: Duration, deadline: Duration) -> Self {
        Self {
            polling: Polling { interval, deadline },
            ..self
        }
    }

    async fn run(&self, request: &VideoRequest) -> Result<Billed<Media>, ProviderError> {
        let model = model(&request.model).ok_or_else(|| {
            ProviderError::fatal(format!("{NAME}: {:?} is not a video model", request.model))
        })?;
        let fingerprint = fingerprint(model, request);
        let sent = match self.remembered(fingerprint) {
            // An earlier attempt sent this clip: look it up, never send it
            // again under a new taskUUID.
            Some(sent) => sent,
            None => {
                let key = self.runware.key().await?;
                let task_uuid = uuid::Uuid::new_v4().to_string();
                let sent = Sent {
                    task: task(model, request, &task_uuid),
                    task_uuid,
                    key,
                    at: Instant::now(),
                };
                self.remember(fingerprint, sent.clone());
                if let Err(error) = self.submit(&sent).await {
                    self.forget(fingerprint);
                    return Err(error);
                }
                sent
            }
        };
        let result = match self.finished(&sent).await {
            Ok(result) => result,
            Err(failure) => {
                if task_over(&failure) {
                    self.forget(fingerprint);
                }
                return Err(failure.into_error());
            }
        };
        // A download that fails is retried by polling the same task again:
        // the clip is paid for, and its URL lasts 7 days.
        let bytes = self.video(&sent.key, &result.data).await?;
        self.forget(fingerprint);
        let cost = result.cost.unwrap_or_else(|| model.price(request.duration));
        Ok(Billed::new(
            Media {
                bytes,
                extension: "mp4",
            },
            Provider::Runware,
            cost,
        ))
    }

    /// Sends the clip's task. A submit with no answer may have arrived, and
    /// one Runware already has (`conflictTaskUUID`) is running: both are
    /// polled.
    async fn submit(&self, sent: &Sent) -> Result<(), ProviderError> {
        match self.runware.send(&sent.key, sent.task.clone()).await {
            Ok(_) | Err(Failure::NoAnswer(_)) => Ok(()),
            Err(failure) if failure.code() == Some("conflictTaskUUID") => Ok(()),
            Err(failure) => Err(failure.into_error()),
        }
    }

    /// The clip's task once it is no longer processing. Past the deadline
    /// the attempt fails retryably and the task stays remembered.
    async fn finished(&self, sent: &Sent) -> Result<TaskResult, Failure> {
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
                    self.submit(sent).await.map_err(|error| Failure::Refused {
                        error,
                        code: String::new(),
                    })?;
                }
                Err(failure) => return Err(failure),
            }
            if started.elapsed() >= self.polling.deadline {
                return Err(Failure::NoAnswer(sent.key.tag(ProviderError::retryable(
                    format!(
                        "{NAME}: the Motion Clip was not ready after {} s; it is looked up again on the retry",
                        self.polling.deadline.as_secs()
                    ),
                ))));
            }
        }
    }

    /// The finished clip's bytes.
    async fn video(&self, key: &AccountKey, data: &Value) -> Result<Vec<u8>, ProviderError> {
        match data.get("videoURL").and_then(Value::as_str) {
            Some(url) => self
                .runware
                .download(url, "Motion Clip")
                .await
                .map_err(|error| key.tag(error)),
            None => Err(key.tag(ProviderError::retryable(format!(
                "{NAME} answered without a video"
            )))),
        }
    }

    fn remembered(&self, fingerprint: u64) -> Option<Sent> {
        self.sent.lock().ok()?.get(&fingerprint).cloned()
    }

    fn remember(&self, fingerprint: u64, sent: Sent) {
        if let Ok(mut clips) = self.sent.lock() {
            clips.retain(|_, clip| clip.at.elapsed() < FORGET_AFTER);
            clips.insert(fingerprint, sent);
        }
    }

    fn forget(&self, fingerprint: u64) {
        if let Ok(mut clips) = self.sent.lock() {
            clips.remove(&fingerprint);
        }
    }
}

/// The `videoInference` task of one clip.
fn task(model: &Model, request: &VideoRequest, task_uuid: &str) -> Value {
    let mut task = json!({
        "taskType": "videoInference",
        "taskUUID": task_uuid,
        "model": model.air,
        "positivePrompt": request.styled_prompt(),
        "inputs": { "frameImages": [data_uri(&request.image)] },
        "duration": model.duration(request.duration),
        "deliveryMethod": "async",
        "outputType": "URL",
        "outputFormat": "MP4",
        "numberResults": 1,
    });
    if let Some((width, height)) = model.size {
        task["width"] = json!(width);
        task["height"] = json!(height);
    }
    task
}

/// Identifies a clip across attempts: the same model, prompt, first frame,
/// length and frame.
fn fingerprint(model: &Model, request: &VideoRequest) -> u64 {
    let mut hasher = DefaultHasher::new();
    model.air.hash(&mut hasher);
    request.styled_prompt().hash(&mut hasher);
    request.image.bytes.hash(&mut hasher);
    model.tenths(request.duration).hash(&mut hasher);
    (request.width, request.height).hash(&mut hasher);
    hasher.finish()
}

/// Whether a failed poll ended the clip's task, so a retry sends a new one:
/// the task failed, or Runware refused for good. A poll that got no answer,
/// or was turned away for load, leaves the task to be polled again.
fn task_over(failure: &Failure) -> bool {
    match failure {
        Failure::NoAnswer(_) => false,
        Failure::Failed { .. } => true,
        Failure::Refused { error, code } => {
            !error.retryable
                || matches!(
                    code.as_str(),
                    "timeoutProvider" | "providerRateLimitExceeded"
                )
        }
    }
}

impl VideoGenerator for RunwareVideo {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.run(request))
    }

    fn quote(&self, model_id: &str, duration: Duration) -> Cost {
        list_price(model_id, duration)
    }

    /// 12 s for Seedance, 10 s for Kling.
    fn longest_clip(&self, model_id: &str) -> Duration {
        model(model_id).map_or(Duration::from_secs(5), Model::longest_clip)
    }
}
