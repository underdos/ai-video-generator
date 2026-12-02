//! The Idea Gate from the browser (S2-01 `W9ARBI`, S2-02 `ghzDE`): the
//! server functions that load research progress and the proposed Ideas and
//! answer the gate, and the plain data they exchange. Studio decides; this
//! module only translates.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

/// The Idea Gate of the Production `id`.
pub fn idea_gate_path(id: i64) -> String {
    format!("/produksi/{id}/ide")
}

/// Where the gate stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IdeaGateStateView {
    Researching,
    Waiting,
    Chosen,
    Rejected,
    Failed,
}

/// One stage of the research run, as the progress card lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageView {
    /// `web_search`, `youtube`, `scoring`, or `composing`.
    pub kind: String,
    pub label: String,
    /// `pending`, `running`, `done`, or `failed`.
    pub state: String,
    /// `23 sumber dibaca`, `Membandingkan dengan 14 video lama`, ...
    pub meta: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceView {
    /// `web`, `video`, or `discussion`.
    pub kind: String,
    pub text: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdeaView {
    pub id: i64,
    pub title: String,
    pub angle: String,
    pub source_label: String,
    pub score: u8,
    pub trend: u8,
    pub niche_fit: u8,
    pub novelty: u8,
    pub evidence: Vec<EvidenceView>,
    pub reasoning: String,
    pub edited: bool,
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdeaGateView {
    pub id: i64,
    pub niche_id: i64,
    pub niche_name: String,
    pub dry_run: bool,
    pub state: IdeaGateStateView,
    pub round: u32,
    pub guidance: Option<String>,
    pub stages: Vec<StageView>,
    pub ideas: Vec<IdeaView>,
    pub discarded: u32,
    pub novelty_threshold: u8,
    /// `HH:MM` (UTC) the research run started.
    pub started_at: String,
    /// `HH:MM` (UTC) it finished.
    pub researched_at: Option<String>,
    pub error: Option<String>,
    /// The Pipeline Strip: label and step state.
    pub pipeline: Vec<(String, String)>,
}

/// The Operator's answer at the gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IdeaAnswer {
    Choose {
        idea: i64,
    },
    Edit {
        idea: i64,
        title: String,
        angle: String,
    },
    /// Reject every Idea and research again, steered by `guidance`.
    ResearchAgain {
        guidance: String,
    },
    /// Reject every Idea and end the Production.
    RejectAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IdeaAnswerOutcome {
    Done,
    NotFound,
    /// The gate is not waiting (researching, or already answered).
    NotWaiting,
    /// The Idea is no longer offered; reload.
    IdeaNotFound,
    TitleMissing,
}

/// Idea Gate: `POST /api/idea-gate/load`. `None` when the Production does
/// not exist or its Idea was the Operator's own.
#[server(endpoint = "idea-gate/load")]
pub async fn load_idea_gate(id: i64) -> Result<Option<IdeaGateView>, ServerFnError> {
    let studio = studio()?;
    let Some(gate) = studio.idea_gate(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(convert::view(gate, &production)))
}

/// Idea Gate: `POST /api/idea-gate/answer` (JSON).
#[server(endpoint = "idea-gate/answer", input = Json)]
pub async fn answer_idea_gate(
    id: i64,
    answer: IdeaAnswer,
) -> Result<IdeaAnswerOutcome, ServerFnError> {
    use studio::{IdeaEdit, IdeaGateError};

    let studio = studio()?;
    let id = id.into();
    let result = match answer {
        IdeaAnswer::Choose { idea } => studio.choose_idea(id, idea.into()).await,
        IdeaAnswer::Edit { idea, title, angle } => {
            studio
                .edit_idea(id, idea.into(), IdeaEdit { title, angle })
                .await
        }
        IdeaAnswer::ResearchAgain { guidance } => {
            studio.research_again(id, Some(guidance.as_str())).await
        }
        IdeaAnswer::RejectAll => studio.reject_ideas(id).await,
    };
    match result {
        Ok(()) => Ok(IdeaAnswerOutcome::Done),
        Err(IdeaGateError::NotFound) => Ok(IdeaAnswerOutcome::NotFound),
        Err(IdeaGateError::NotWaiting) => Ok(IdeaAnswerOutcome::NotWaiting),
        Err(IdeaGateError::IdeaNotFound) => Ok(IdeaAnswerOutcome::IdeaNotFound),
        Err(IdeaGateError::TitleMissing) => Ok(IdeaAnswerOutcome::TitleMissing),
        Err(IdeaGateError::Studio(error)) => Err(internal(error)),
    }
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Idea Gate request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Idea Gate types and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{
        IdeaGate, IdeaGateState, Production, ResearchStage, ResearchStageKind, SignalKind,
        StageState, TrendSourceKind,
    };

    use super::{EvidenceView, IdeaGateStateView, IdeaGateView, IdeaView, StageView};

    fn hh_mm(at: time::OffsetDateTime) -> String {
        format!("{:02}:{:02}", at.hour(), at.minute())
    }

    fn stage_view(stage: &ResearchStage, gate: &IdeaGate) -> StageView {
        let state = match stage.state {
            StageState::Pending => "pending",
            StageState::Running => "running",
            StageState::Done => "done",
            StageState::Failed => "failed",
        };
        let (kind, label, meta) = match stage.kind {
            ResearchStageKind::Source(TrendSourceKind::WebSearch) => (
                "web_search",
                "Web search · berita & forum".to_owned(),
                stage
                    .count
                    .map(|count| format!("{count} sumber dibaca"))
                    .unwrap_or_default(),
            ),
            ResearchStageKind::Source(TrendSourceKind::YouTube) => (
                "youtube",
                "YouTube Data API · Most Popular & pencarian".to_owned(),
                stage
                    .count
                    .map(|count| format!("{count} video"))
                    .unwrap_or_default(),
            ),
            ResearchStageKind::Scoring => (
                "scoring",
                "Menilai tren, kecocokan Niche & Novelty".to_owned(),
                stage
                    .count
                    .map(|count| format!("Membandingkan dengan {count} video lama"))
                    .unwrap_or_default(),
            ),
            ResearchStageKind::Composing => (
                "composing",
                "Menyusun 5 Idea + Trend Evidence".to_owned(),
                match (stage.count, gate.discarded) {
                    (Some(count), 0) => format!("{count} Idea"),
                    (Some(count), discarded) => format!(
                        "{count} Idea · {discarded} dibuang (Novelty < {})",
                        gate.novelty_threshold
                    ),
                    (None, _) => String::new(),
                },
            ),
        };
        let meta = match (&stage.error, stage.state) {
            (Some(error), _) => format!("Dilewati · {error}"),
            (None, StageState::Running) if meta.is_empty() => "Berjalan…".to_owned(),
            _ => meta,
        };
        StageView {
            kind: kind.to_owned(),
            label,
            state: state.to_owned(),
            meta,
        }
    }

    pub fn view(gate: IdeaGate, production: &Production) -> IdeaGateView {
        let stages = gate
            .stages
            .iter()
            .map(|stage| stage_view(stage, &gate))
            .collect();
        IdeaGateView {
            id: gate.production.get(),
            niche_id: production.niche.get(),
            niche_name: gate.niche_name.clone(),
            dry_run: gate.dry_run,
            state: match gate.state {
                IdeaGateState::Researching => IdeaGateStateView::Researching,
                IdeaGateState::Waiting => IdeaGateStateView::Waiting,
                IdeaGateState::Chosen => IdeaGateStateView::Chosen,
                IdeaGateState::Rejected => IdeaGateStateView::Rejected,
                IdeaGateState::Failed => IdeaGateStateView::Failed,
            },
            round: gate.round,
            guidance: gate.guidance.clone(),
            stages,
            ideas: gate
                .ideas
                .into_iter()
                .map(|idea| IdeaView {
                    id: idea.id.get(),
                    title: idea.title,
                    angle: idea.angle,
                    source_label: idea.source_label,
                    score: idea.score,
                    trend: idea.trend,
                    niche_fit: idea.niche_fit,
                    novelty: idea.novelty,
                    evidence: idea
                        .evidence
                        .into_iter()
                        .map(|evidence| EvidenceView {
                            kind: match evidence.kind {
                                SignalKind::Web => "web",
                                SignalKind::Video => "video",
                                SignalKind::Discussion => "discussion",
                            }
                            .to_owned(),
                            text: evidence.text,
                            url: evidence.url,
                        })
                        .collect(),
                    reasoning: idea.reasoning,
                    edited: idea.edited,
                    chosen: idea.chosen,
                })
                .collect(),
            discarded: gate.discarded,
            novelty_threshold: gate.novelty_threshold,
            started_at: hh_mm(gate.started_at),
            researched_at: gate.researched_at.map(hh_mm),
            error: gate.error,
            pipeline: crate::productions::pipeline_strip(production),
        }
    }
}
