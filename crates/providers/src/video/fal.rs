//! The fal.ai video adapter, on the fal.ai queue (`crate::fal`): the
//! Scene's still goes up as the first frame (a data URI), the job is polled
//! until `COMPLETED`, then the clip it names is downloaded.
//!
//! fal.ai does not report a cost per job, so the adapter prices each clip
//! from its own table of per-model, per-second prices for the length it
//! asks for (spec #1, Further Notes).

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde::Deserialize;
use serde_json::json;

use super::{VideoGenerator, VideoRequest};
use crate::fal::{FalQueue, aspect_ratio};
use crate::keys::ProviderEndpoints;
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The model used when a request names none.
const DEFAULT_MODEL: &str = "fal-ai/kling-video/v2.1/standard/image-to-video";

struct Model {
    id: &'static str,
    /// The clip lengths the model makes, in whole seconds, shortest first.
    lengths: &'static [u32],
    /// What one second of clip costs.
    per_second: Cost,
    /// The model takes an `aspect_ratio`; others follow the first frame.
    aspect_ratio: bool,
}

/// fal.ai's list prices for the video models a Niche can choose.
const MODELS: [Model; 3] = [
    Model {
        id: "fal-ai/kling-video/v2.1/standard/image-to-video",
        lengths: &[5, 10],
        per_second: Cost::from_cents(5),
        aspect_ratio: true,
    },
    Model {
        id: "fal-ai/kling-video/v2.1/pro/image-to-video",
        lengths: &[5, 10],
        per_second: Cost::from_cents(9),
        aspect_ratio: true,
    },
    Model {
        id: "fal-ai/minimax/hailuo-02/standard/image-to-video",
        lengths: &[6, 10],
        per_second: Cost::from_micros(45_000),
        aspect_ratio: false,
    },
];

/// Any other model is asked for 5 s clips and priced on the safe side.
const OTHER_MODEL: Model = Model {
    id: "",
    lengths: &[5],
    per_second: Cost::from_cents(10),
    aspect_ratio: false,
};

fn model(id: &str) -> &'static Model {
    let id = if id.trim().is_empty() {
        DEFAULT_MODEL
    } else {
        id.trim()
    };
    MODELS
        .iter()
        .find(|model| model.id == id)
        .unwrap_or(&OTHER_MODEL)
}

impl Model {
    /// The shortest length that covers `duration`, or the longest.
    fn length_for(&self, duration: Duration) -> u32 {
        let longest = self.lengths.last().copied().unwrap_or(5);
        self.lengths
            .iter()
            .copied()
            .find(|seconds| Duration::from_secs(u64::from(*seconds)) >= duration)
            .unwrap_or(longest)
    }

    fn price(&self, duration: Duration) -> Cost {
        self.per_second * i64::from(self.length_for(duration))
    }
}

/// The real adapter, on the fal.ai queue.
#[derive(Clone, Debug)]
pub struct FalVideo {
    queue: FalQueue,
}

impl FalVideo {
    /// Polls every five seconds and gives a job fifteen minutes: video
    /// models take minutes per clip.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            queue: FalQueue::new(
                endpoints,
                keys,
                Duration::from_secs(5),
                Duration::from_secs(900),
            ),
        }
    }

    /// How often a job's status is asked, and how long a job may take
    /// before the attempt counts as failed (retryably).
    pub fn with_polling(mut self, interval: Duration, deadline: Duration) -> Self {
        self.queue = self.queue.with_polling(interval, deadline);
        self
    }

    async fn run(&self, request: &VideoRequest) -> Result<Billed<Media>, ProviderError> {
        let model_id = if request.model.trim().is_empty() {
            DEFAULT_MODEL
        } else {
            request.model.trim()
        };
        let model = model(model_id);
        let image = format!(
            "data:{};base64,{}",
            image_type(request.image.extension),
            base64::engine::general_purpose::STANDARD.encode(&request.image.bytes)
        );
        let mut body = json!({
            "prompt": request.styled_prompt(),
            "image_url": image,
            "duration": model.length_for(request.duration).to_string(),
        });
        if model.aspect_ratio {
            body["aspect_ratio"] = json!(aspect_ratio(request.width, request.height));
        }
        let result: JobResult = self.queue.run(model_id, &body, "video").await?;
        let video = result
            .video
            .ok_or_else(|| ProviderError::retryable("fal.ai: the job returned no video"))?;
        let bytes = self.queue.download(&video.url, "video").await?;
        Ok(Billed {
            value: Media {
                bytes,
                extension: extension(video.content_type.as_deref()),
            },
            provider: Provider::Fal,
            cost: model.price(request.duration),
            estimate: None,
        })
    }
}

impl VideoGenerator for FalVideo {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.run(request))
    }

    fn quote(&self, model_id: &str, duration: Duration) -> Cost {
        model(model_id).price(duration)
    }

    fn longest_clip(&self, model_id: &str) -> Duration {
        let model = model(model_id);
        Duration::from_secs(u64::from(model.lengths.last().copied().unwrap_or(5)))
    }
}

fn image_type(extension: &str) -> &'static str {
    match extension {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    }
}

fn extension(content_type: Option<&str>) -> &'static str {
    match content_type {
        Some("video/webm") => "webm",
        Some("video/quicktime") => "mov",
        _ => "mp4",
    }
}

#[derive(Debug, Deserialize)]
struct JobResult {
    #[serde(default)]
    video: Option<JobVideo>,
}

#[derive(Debug, Deserialize)]
struct JobVideo {
    url: String,
    #[serde(default)]
    content_type: Option<String>,
}
