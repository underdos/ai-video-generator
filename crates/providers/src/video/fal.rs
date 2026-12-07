//! The fal.ai video adapter, on the fal.ai queue (`crate::fal`): the
//! Scene's still goes up as the first frame (a data URI), the job is polled
//! until `COMPLETED`, then the clip it names is downloaded.
//!
//! fal.ai does not report a cost per job, so the adapter prices each clip
//! from its own table of per-model, per-second prices for the length it
//! asks for (spec #1, Further Notes). The prices were read from each
//! model's fal.ai page on 2026-12-06 (see
//! `docs/research/image-video-providers.md`).

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde::Deserialize;
use serde_json::json;

use super::{VideoGenerator, VideoRequest};
use crate::fal::FalQueue;
use crate::keys::ProviderEndpoints;
use crate::media::aspect_ratio;
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// The model used when a request names none.
const DEFAULT_MODEL: &str = "fal-ai/kling-video/v2.1/standard/image-to-video";

struct Model {
    id: &'static str,
    /// The clip lengths the model makes, in whole seconds, shortest first.
    lengths: &'static [u32],
    price: Price,
    /// How the model is told the clip's shape and size.
    shape: Shape,
}

/// What fal.ai charges for one clip of a model.
#[derive(Debug, Clone, Copy)]
enum Price {
    PerSecond(Cost),
    /// `first` for the first `seconds`, then `per_second` for each further
    /// second (Kling).
    FirstSecondsThen {
        seconds: u32,
        first: Cost,
        per_second: Cost,
    },
    /// Per million video tokens, where a clip's tokens are
    /// width × height × fps × seconds / 1024 (Seedance).
    VideoTokens {
        width: u64,
        height: u64,
        fps: u64,
        per_million: Cost,
    },
}

#[derive(Debug, Clone, Copy)]
enum Shape {
    /// The clip follows the first frame.
    FirstFrame,
    /// `aspect_ratio: "9:16"`.
    AspectRatio,
    /// `aspect_ratio` and `resolution` (e.g. `"720p"`).
    AspectRatioAt(&'static str),
}

/// fal.ai's list prices for the video models a Niche can choose.
const MODELS: [Model; 4] = [
    Model {
        id: "fal-ai/bytedance/seedance/v1/pro/fast/image-to-video",
        lengths: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        // 720p: 720×1280 (or 1280×720) at 24 fps.
        price: Price::VideoTokens {
            width: 720,
            height: 1280,
            fps: 24,
            per_million: Cost::from_cents(100),
        },
        shape: Shape::AspectRatioAt("720p"),
    },
    Model {
        id: "fal-ai/kling-video/v2.1/standard/image-to-video",
        lengths: &[5, 10],
        price: Price::FirstSecondsThen {
            seconds: 5,
            first: Cost::from_cents(28),
            per_second: Cost::from_micros(56_000),
        },
        shape: Shape::AspectRatio,
    },
    Model {
        id: "fal-ai/kling-video/v2.1/pro/image-to-video",
        lengths: &[5, 10],
        price: Price::FirstSecondsThen {
            seconds: 5,
            first: Cost::from_cents(49),
            per_second: Cost::from_micros(98_000),
        },
        shape: Shape::AspectRatio,
    },
    Model {
        id: "fal-ai/minimax/hailuo-02/standard/image-to-video",
        lengths: &[6, 10],
        price: Price::PerSecond(Cost::from_micros(45_000)),
        shape: Shape::FirstFrame,
    },
];

/// Any other model is asked for 5 s clips and priced on the safe side.
const OTHER_MODEL: Model = Model {
    id: "",
    lengths: &[5],
    price: Price::PerSecond(Cost::from_cents(10)),
    shape: Shape::FirstFrame,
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

/// What a clip of `model_id` playing at least `duration` costs.
pub(super) fn list_price(model_id: &str, duration: Duration) -> Cost {
    model(model_id).price(duration)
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
        let seconds = self.length_for(duration);
        match self.price {
            Price::PerSecond(cost) => cost * i64::from(seconds),
            Price::FirstSecondsThen {
                seconds: included,
                first,
                per_second,
            } => first + per_second * i64::from(seconds.saturating_sub(included)),
            Price::VideoTokens {
                width,
                height,
                fps,
                per_million,
            } => {
                let tokens = width * height * fps * u64::from(seconds) / 1024;
                let tokens = i64::try_from(tokens).unwrap_or(i64::MAX);
                Cost::from_micros(per_million.micros().saturating_mul(tokens) / 1_000_000)
            }
        }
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
        match model.shape {
            Shape::FirstFrame => {}
            Shape::AspectRatio => {
                body["aspect_ratio"] = json!(aspect_ratio(request.width, request.height));
            }
            Shape::AspectRatioAt(resolution) => {
                body["aspect_ratio"] = json!(aspect_ratio(request.width, request.height));
                body["resolution"] = json!(resolution);
            }
        }
        let result: JobResult = self.queue.run(model_id, &body, "video").await?;
        let video = result
            .video
            .ok_or_else(|| ProviderError::retryable("fal.ai: the job returned no video"))?;
        let bytes = self.queue.download(&video.url, "video").await?;
        Ok(Billed::new(
            Media {
                bytes,
                extension: extension(video.content_type.as_deref()),
            },
            Provider::Fal,
            model.price(request.duration),
        ))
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
