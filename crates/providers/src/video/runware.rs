//! The Runware video adapter: Seedance 1.0 Pro Fast at 720p and Kling 2.5
//! Turbo Standard, one `videoInference` task per Motion Clip on the shared
//! client ([`crate::runware::Runware`]). The Scene's still is the clip's
//! first frame (`inputs.frameImages`, exactly one).
//!
//! Delivery is async: the submit only acknowledges the task, and the clip
//! is polled with `getResponse` by its `taskUUID` every 5 s, for up to 10
//! minutes, then downloaded from its `videoURL`. A clip is never sent twice
//! under two `taskUUID`s, so it is never billed twice: the shared task flow
//! ([`crate::runware::Tasks`]) remembers it across the step's retries until
//! it is downloaded or its task is over.
//!
//! The ledger records the `cost` Runware reports (`includeCost`); when the
//! answer has none, and for every estimate, the adapter's list prices. AIRs,
//! sizes, lengths and prices were read from each model's `schema.json` on
//! 2026-12-07 (`docs/research/rewind-runware.md` §2.9).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::{VideoGenerator, VideoRequest};
use crate::keys::ProviderEndpoints;
use crate::runware::{self, Polling, Runware, RunwareModel, Tasks};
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

impl RunwareModel for Model {
    fn air(&self) -> &'static str {
        self.air
    }
}

fn model(air: &str) -> Option<&'static Model> {
    runware::model(&MODELS, air)
}

/// What a clip of the model `air` playing at least `duration` costs at list
/// price; zero for a model the adapter refuses.
pub(super) fn list_price(air: &str, duration: Duration) -> Cost {
    model(air).map_or(Cost::ZERO, |model| model.price(duration))
}

/// Every 5 s, for up to 10 minutes per attempt.
const POLLING: Polling = Polling {
    interval: Duration::from_secs(5),
    deadline: Duration::from_secs(600),
};

/// How long one request may take: a submit and a poll answer at once; a
/// download is a clip of a few MB.
const TIMEOUT: Duration = Duration::from_secs(120);

/// The real adapter.
#[derive(Clone, Debug)]
pub struct RunwareVideo {
    tasks: Tasks,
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
            tasks: Tasks::new(
                Runware::with_timeout(endpoints, keys, timeout),
                POLLING,
                "Motion Clip",
            ),
        }
    }

    /// Polls every `interval`, giving an attempt up after `deadline`
    /// (tests).
    #[must_use]
    pub fn with_polling(self, interval: Duration, deadline: Duration) -> Self {
        Self {
            tasks: self.tasks.with_polling(interval, deadline),
        }
    }

    async fn run(&self, request: &VideoRequest) -> Result<Billed<Media>, ProviderError> {
        let model = model(&request.model).ok_or_else(|| {
            ProviderError::fatal(format!("{NAME}: {:?} is not a video model", request.model))
        })?;
        let finished = self.tasks.run(task(model, request)).await?;
        // A download that fails is retried by polling the same task again:
        // the clip is paid for, and its URL lasts 7 days.
        let bytes = self.tasks.download(&finished, "videoURL").await?;
        self.tasks.done(&finished);
        let cost = finished
            .result
            .cost
            .unwrap_or_else(|| model.price(request.duration));
        Ok(Billed::new(
            Media {
                bytes,
                extension: "mp4",
            },
            Provider::Runware,
            cost,
        ))
    }
}

/// The `videoInference` task of one clip.
fn task(model: &Model, request: &VideoRequest) -> Value {
    let mut task = json!({
        "taskType": "videoInference",
        "model": model.air,
        "positivePrompt": request.styled_prompt(),
        "inputs": { "frameImages": [request.image.data_uri()] },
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
