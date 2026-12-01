//! The Storyboard Gate from the browser (S1-13): the server functions that
//! load a Production's Storyboard and answer the gate, and the plain data
//! they exchange. Studio decides; this module only translates.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The Storyboard Gate screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryboardView {
    pub id: i64,
    pub idea: String,
    /// The Production waits at the Storyboard Gate.
    pub at_gate: bool,
    /// The pipeline strip: label and step state (`done`, `waiting`, ...).
    pub pipeline: Vec<(String, String)>,
    /// `9:16` or `16:9`: the shape of every still.
    pub aspect_ratio: String,
    pub tiles: Vec<TileView>,
    /// Every voiced Line on one track, for *Putar semua*.
    pub voice_track_url: Option<String>,
    /// `0:58`
    pub voiced: String,
    /// `5 · Animated Still`
    pub scene_summary: String,
    /// `$0.00`: what visual production will cost once approved.
    pub estimated_cost: String,
    /// `$2.46`: the Video Budget left.
    pub budget_left: String,
    /// `$0.04`: one still made again.
    pub still_price: String,
}

/// One Storyboard Tile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileView {
    pub scene_id: i64,
    pub number: u32,
    /// `Animated Still` or `Motion Clip`.
    pub kind: String,
    /// `6.8s`
    pub duration: String,
    /// The Scene's visual description.
    pub caption: String,
    pub still_url: Option<String>,
    pub audio_url: Option<String>,
    pub regenerating: bool,
    pub feedback: Option<String>,
    /// Why the latest regeneration failed.
    pub error: Option<String>,
}

/// How the gate took an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateAnswer {
    Accepted,
    /// The Production is not (or no longer) waiting at the gate.
    NotAtGate,
    /// A still is still being made again.
    Regenerating,
    /// No such Production or Scene.
    NotFound,
}

impl GateAnswer {
    /// What the Operator is told when the answer was not taken.
    pub fn message(self) -> Option<&'static str> {
        match self {
            GateAnswer::Accepted => None,
            GateAnswer::NotAtGate => Some("Produksi ini tidak sedang menunggu di Storyboard Gate."),
            GateAnswer::Regenerating => Some("Tunggu sampai still selesai dibuat ulang."),
            GateAnswer::NotFound => Some("Scene atau Produksi ini tidak ditemukan."),
        }
    }
}

/// `POST /api/storyboard/load`. `None` when the Production `id` does not
/// exist.
#[server(endpoint = "storyboard/load")]
pub async fn load_storyboard(id: i64) -> Result<Option<StoryboardView>, ServerFnError> {
    let studio = studio()?;
    let Some(storyboard) = studio.storyboard(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(convert::view(storyboard, &production)))
}

/// *Ulangi*: `POST /api/storyboard/regenerate`. Makes the still of
/// `scene` again, with the Operator's optional `feedback`.
#[server(endpoint = "storyboard/regenerate")]
pub async fn regenerate_still(
    production: i64,
    scene: i64,
    feedback: String,
) -> Result<GateAnswer, ServerFnError> {
    let result = studio()?
        .regenerate_still(production.into(), scene.into(), Some(feedback))
        .await;
    convert::answer(result)
}

/// *Setujui Storyboard*: `POST /api/storyboard/approve`.
#[server(endpoint = "storyboard/approve")]
pub async fn approve_storyboard(production: i64) -> Result<GateAnswer, ServerFnError> {
    let result = studio()?.approve_storyboard(production.into()).await;
    convert::answer(result)
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Storyboard request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Storyboard types and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{Production, StepState, Storyboard, StoryboardGateError, VisualKind};

    use super::{GateAnswer, ServerFnError, StoryboardView, TileView, internal};
    use crate::productions::media_url;

    pub fn answer(result: Result<(), StoryboardGateError>) -> Result<GateAnswer, ServerFnError> {
        match result {
            Ok(()) => Ok(GateAnswer::Accepted),
            Err(StoryboardGateError::NotAtGate) => Ok(GateAnswer::NotAtGate),
            Err(StoryboardGateError::Regenerating) => Ok(GateAnswer::Regenerating),
            Err(StoryboardGateError::ProductionNotFound | StoryboardGateError::SceneNotFound) => {
                Ok(GateAnswer::NotFound)
            }
            Err(StoryboardGateError::Studio(error)) => Err(internal(error)),
        }
    }

    fn kind_label(kind: VisualKind) -> &'static str {
        match kind {
            VisualKind::AnimatedStill => "Animated Still",
            VisualKind::MotionClip => "Motion Clip",
        }
    }

    fn state_code(state: StepState) -> &'static str {
        match state {
            StepState::Pending => "pending",
            StepState::Running => "running",
            StepState::Waiting => "waiting",
            StepState::Done => "done",
            StepState::Failed => "failed",
        }
    }

    /// The pipeline strip's label of a step; the Publish Kit is not shown.
    fn strip_label(slug: &str) -> Option<&'static str> {
        Some(match slug {
            "idea" => "Idea",
            "story" => "Story",
            "voices" => "Suara",
            "storyboard" => "Storyboard",
            "visuals" => "Visual",
            "music" => "Musik",
            "assembly" => "Final Video",
            _ => return None,
        })
    }

    /// `0:58`
    fn clock(duration: std::time::Duration) -> String {
        let seconds = (duration.as_millis() + 500) / 1000;
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    /// `6.8s`
    fn seconds(duration: std::time::Duration) -> String {
        format!("{:.1}s", duration.as_secs_f64())
    }

    pub fn view(storyboard: Storyboard, production: &Production) -> StoryboardView {
        let id = storyboard.production.get();
        let mut kinds: Vec<(&'static str, usize)> = Vec::new();
        for scene in &storyboard.scenes {
            let label = kind_label(scene.visual_kind);
            match kinds.iter_mut().find(|(existing, _)| *existing == label) {
                Some((_, count)) => *count += 1,
                None => kinds.push((label, 1)),
            }
        }
        let scene_summary = match kinds.as_slice() {
            [] => "0".to_owned(),
            [(label, count)] => format!("{count} · {label}"),
            many => many
                .iter()
                .map(|(label, count)| format!("{count} {label}"))
                .collect::<Vec<_>>()
                .join(" · "),
        };
        let left = storyboard.video_budget.cents() * 10_000 - storyboard.spent.micros();
        StoryboardView {
            id,
            idea: storyboard.idea,
            at_gate: storyboard.at_gate,
            pipeline: production
                .steps
                .iter()
                .filter_map(|step| {
                    strip_label(step.step.slug())
                        .map(|label| (label.to_owned(), state_code(step.state).to_owned()))
                })
                .collect(),
            aspect_ratio: production.format.aspect_ratio.to_string(),
            tiles: storyboard
                .scenes
                .into_iter()
                .map(|scene| TileView {
                    scene_id: scene.id.get(),
                    number: scene.number,
                    kind: kind_label(scene.visual_kind).to_owned(),
                    duration: seconds(scene.duration),
                    caption: scene.visual_description,
                    still_url: scene.still.map(|key| media_url(id, &key)),
                    audio_url: scene.audio.map(|key| media_url(id, &key)),
                    regenerating: scene.regenerating,
                    feedback: scene.feedback,
                    error: scene.regenerate_error,
                })
                .collect(),
            voice_track_url: storyboard.voice_track.map(|key| media_url(id, &key)),
            voiced: clock(storyboard.voiced),
            scene_summary,
            estimated_cost: storyboard.estimated_cost.to_string(),
            budget_left: studio::Cost::from_micros(left).to_string(),
            still_price: storyboard.still_price.to_string(),
        }
    }
}
