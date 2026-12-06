//! The Google Gemini video adapter: Omni Flash (`gemini-omni-1.2-flash`)
//! on the Interactions endpoint (`crate::google`). One interaction per
//! Motion Clip; the Scene's still goes in as an `image` part before the
//! prompt, so the clip starts from it.
//!
//! A model id names its resolution: `gemini-omni-1.2-flash@360p` or
//! `@720p`. Omni Flash makes clips of any whole second from 3 to 15 s, so a
//! clip is asked for at the requested length rounded up to a whole second,
//! at least 3 s and at most 15 s; the Compositor trims it to the Scene.
//! The model always adds an audio track, which the Compositor discards.
//!
//! Delivery: a clip comes back inline as base64 unless `delivery: "uri"` is
//! asked for, which Google advises for videos over 4 MB and which needs the
//! interaction stored (`store: true`). A 360p clip stays well under 4 MB and
//! is asked for inline; a 720p clip of up to 15 s may not, so it is asked
//! for by `uri`, and its file is polled until ACTIVE and then downloaded.
//! Whichever way Google answers is read.
//!
//! Google prices a clip by its resolution and length, so the adapter prices
//! each clip from its own table of Google's list prices, read from the
//! pricing page on 2026-12-06. The prices hold even when the Google
//! Developer Program credit pays (spec #54, US 14).

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use super::{VideoGenerator, VideoRequest};
use crate::fal::aspect_ratio;
use crate::google::{Delivered, Interactions, NAME, image_part};
use crate::keys::ProviderEndpoints;
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// Omni Flash, the only Google video model a Niche can choose.
const MODEL: &str = "gemini-omni-1.2-flash";

/// The resolutions a Niche can choose, with their list price per second of
/// clip and whether the clip is asked for by `uri`.
const RESOLUTIONS: [Variant; 2] = [
    Variant {
        resolution: "360p",
        per_second: Cost::from_micros(23_000),
        by_uri: false,
    },
    Variant {
        resolution: "720p",
        per_second: Cost::from_micros(70_000),
        by_uri: true,
    },
];

/// The shortest and longest clip Omni Flash makes, in whole seconds.
const SHORTEST_SECONDS: u64 = 3;
const LONGEST_SECONDS: u64 = 15;

/// How long one interaction may take: the call returns only when the clip
/// is made, which takes minutes.
const TIMEOUT: Duration = Duration::from_secs(600);

/// Omni Flash at one resolution.
#[derive(Debug, Clone, Copy)]
struct Variant {
    resolution: &'static str,
    per_second: Cost,
    by_uri: bool,
}

impl Variant {
    fn price(self, duration: Duration) -> Cost {
        self.per_second * i64::try_from(seconds(duration)).unwrap_or(i64::MAX)
    }
}

/// The variant a model id (without its provider) names, or `None` when it
/// is not one a Niche can choose.
fn variant(model_id: &str) -> Option<Variant> {
    let (model, resolution) = model_id.trim().split_once('@')?;
    if model != MODEL {
        return None;
    }
    RESOLUTIONS
        .iter()
        .copied()
        .find(|variant| variant.resolution == resolution)
}

/// The clip length asked for to play at least `duration`: rounded up to a
/// whole second, from 3 to 15 s.
fn seconds(duration: Duration) -> u64 {
    let whole = duration.as_secs() + u64::from(duration.subsec_nanos() > 0);
    whole.clamp(SHORTEST_SECONDS, LONGEST_SECONDS)
}

/// What a clip of `model_id` playing at least `duration` costs; zero for
/// one the adapter refuses.
pub(super) fn list_price(model_id: &str, duration: Duration) -> Cost {
    variant(model_id).map_or(Cost::ZERO, |variant| variant.price(duration))
}

/// The real adapter.
#[derive(Clone, Debug)]
pub struct GoogleVideo {
    interactions: Interactions,
    poll_interval: Duration,
    poll_deadline: Duration,
}

impl GoogleVideo {
    /// Polls a `uri` file every five seconds (as Google's examples do) and
    /// gives it five minutes to become ACTIVE.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            interactions: Interactions::with_timeout(endpoints, keys, TIMEOUT),
            poll_interval: Duration::from_secs(5),
            poll_deadline: Duration::from_secs(300),
        }
    }

    /// How often a `uri` file's state is asked, and how long it may take
    /// to become ACTIVE before the attempt counts as failed (retryably).
    pub fn with_polling(mut self, interval: Duration, deadline: Duration) -> Self {
        self.poll_interval = interval;
        self.poll_deadline = deadline;
        self
    }

    async fn run(&self, request: &VideoRequest) -> Result<Billed<Media>, ProviderError> {
        let variant = variant(&request.model).ok_or_else(|| {
            ProviderError::fatal(format!("{NAME}: {:?} is not a video model", request.model))
        })?;
        let mut response_format = json!({
            "type": "video",
            "aspect_ratio": aspect_ratio(request.width, request.height),
            "duration": format!("{}s", seconds(request.duration)),
            "resolution": variant.resolution,
        });
        let mut body = json!({
            "model": MODEL,
            "input": [
                image_part(&request.image),
                { "type": "text", "text": request.styled_prompt() },
            ],
        });
        if variant.by_uri {
            response_format["delivery"] = json!("uri");
            // "Service-hosted URI delivery requires `store=true`."
            body["store"] = json!(true);
        }
        body["response_format"] = response_format;
        let interaction = self.interactions.create(&body).await?;
        let (bytes, mime_type) = match interaction.delivered("video")? {
            Some(Delivered::Inline(output)) => (output.bytes, output.mime_type),
            Some(Delivered::Uri { uri, mime_type }) => {
                let bytes = self
                    .interactions
                    .download_file(&uri, self.poll_interval, self.poll_deadline)
                    .await?;
                (bytes, mime_type)
            }
            None => {
                let said = interaction.text();
                let message = if said.is_empty() {
                    format!("{NAME}: the interaction returned no video")
                } else {
                    format!("{NAME}: the interaction returned no video: {said}")
                };
                return Err(ProviderError::retryable(message));
            }
        };
        Ok(Billed::new(
            Media {
                bytes,
                extension: extension(mime_type.as_deref()),
            },
            Provider::Google,
            variant.price(request.duration),
        ))
    }
}

impl VideoGenerator for GoogleVideo {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.run(request))
    }

    fn quote(&self, model_id: &str, duration: Duration) -> Cost {
        list_price(model_id, duration)
    }

    /// 15 s, Omni Flash's longest clip.
    fn longest_clip(&self, _model_id: &str) -> Duration {
        Duration::from_secs(LONGEST_SECONDS)
    }
}

fn extension(mime_type: Option<&str>) -> &'static str {
    match mime_type {
        Some("video/webm") => "webm",
        Some("video/quicktime") => "mov",
        _ => "mp4",
    }
}
