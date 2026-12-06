//! The Story Gate from the browser (S1-11 `gycBB`, S1-12 `YdxI8`): the
//! server functions that load the Story and answer the gate, and the plain
//! data they exchange. Studio decides; this module only translates.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

/// The Story Gate of the Production `id`.
pub fn story_gate_path(id: i64) -> String {
    format!("/produksi/{id}/story")
}

/// Where the gate stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateStateView {
    Writing,
    Waiting,
    Revising { revision: u32, feedback: String },
    Approved,
    Rejected,
    Failed,
}

/// How a check came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckTone {
    Passed,
    Warning,
    /// Nothing to judge, e.g. no factual claims in a fictional Story.
    Neutral,
    /// Not run yet.
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckView {
    pub tone: CheckTone,
    /// `Hook · Build · Payoff · CTA`, `Tidak ada pelanggaran`, ...
    pub value: String,
    /// Each finding, e.g. a Content Rule violation.
    pub details: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryGateView {
    pub id: i64,
    pub idea: String,
    pub dry_run: bool,
    pub state: GateStateView,
    /// Revisions asked for so far.
    pub revisions: u32,
    pub title: String,
    /// `9:16` or `16:9`.
    pub aspect_ratio: String,
    pub target_seconds: u32,
    pub word_budget: u32,
    /// Narration speed of the Niche's language, for estimating durations.
    pub ms_per_word: u32,
    pub narrator: Option<String>,
    /// Who speaks: Recurring Characters, new Characters, then the Narrator.
    pub cast: Vec<CastView>,
    /// How many distinct voices speak the Story.
    pub voices: u32,
    pub scenes: Vec<SceneView>,
    pub story_template: CheckView,
    pub content_rules: CheckView,
    pub factual_claims: CheckView,
    /// `$0.12`
    pub spent: String,
    /// `$3.00`
    pub video_budget: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneView {
    pub id: i64,
    /// `Hook · Jembatan kosong`
    pub heading: String,
    pub visual_description: String,
    pub lines: Vec<LineView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineView {
    pub id: i64,
    /// `Narator` or the Character's name.
    pub character: String,
    pub kind: CharacterKind,
    pub text: String,
    /// How to say the Line; empty when it has no note.
    pub delivery: String,
}

/// Who speaks a Line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterKind {
    Narrator,
    /// One of the Niche's Recurring Characters.
    Recurring,
    /// A Character new to this Story.
    New,
}

/// A member of the Cast panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastView {
    pub kind: CharacterKind,
    /// `Narator` or the Character's name.
    pub name: String,
    /// The voice's name; `None` when the provider's default voice speaks.
    pub voice: Option<String>,
}

/// The Operator's answer at the gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoryAnswer {
    Approve,
    Reject,
    Revise {
        feedback: String,
    },
    CancelRevision,
    /// Every Scene in its new order, with its description and Lines.
    Edit {
        scenes: Vec<SceneEditForm>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneEditForm {
    pub id: i64,
    pub visual_description: String,
    /// In order.
    pub lines: Vec<LineEditForm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineEditForm {
    pub id: i64,
    pub text: String,
    /// The delivery note; empty removes it. Never re-voices the Line.
    pub delivery: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoryAnswerOutcome {
    Done,
    NotFound,
    /// The gate is not waiting (writing, revising, or already answered).
    NotWaiting,
    NotRevising,
    FeedbackMissing,
    /// The Story changed meanwhile; reload it.
    StoryChanged,
    /// A Line or description would be empty.
    EmptyText,
}

/// Story Gate: `POST /api/story-gate/load`. `None` when the Production does
/// not exist or has no Story yet.
#[server(endpoint = "story-gate/load")]
pub async fn load_story_gate(id: i64) -> Result<Option<StoryGateView>, ServerFnError> {
    let review = studio()?.story_review(id.into()).await.map_err(internal)?;
    Ok(review.map(convert::view))
}

/// Story Gate: `POST /api/story-gate/answer` (JSON).
#[server(endpoint = "story-gate/answer", input = Json)]
pub async fn answer_story_gate(
    id: i64,
    answer: StoryAnswer,
) -> Result<StoryAnswerOutcome, ServerFnError> {
    use studio::{LineEdit, SceneEdit, StoryEdit, StoryGateError};

    let studio = studio()?;
    let id = id.into();
    let result = match answer {
        StoryAnswer::Approve => studio.approve_story(id).await,
        StoryAnswer::Reject => studio.reject_story(id).await,
        StoryAnswer::Revise { feedback } => studio.request_story_revision(id, &feedback).await,
        StoryAnswer::CancelRevision => studio.cancel_story_revision(id).await,
        StoryAnswer::Edit { scenes } => {
            let edit = StoryEdit {
                scenes: scenes
                    .into_iter()
                    .map(|scene| SceneEdit {
                        id: scene.id.into(),
                        visual_description: scene.visual_description,
                        lines: scene
                            .lines
                            .into_iter()
                            .map(|line| LineEdit {
                                id: line.id.into(),
                                text: line.text,
                                delivery: line.delivery,
                            })
                            .collect(),
                    })
                    .collect(),
            };
            studio.edit_story(id, edit).await
        }
    };
    Ok(match result {
        Ok(()) => StoryAnswerOutcome::Done,
        Err(StoryGateError::NotFound) => StoryAnswerOutcome::NotFound,
        Err(StoryGateError::NotWaiting) => StoryAnswerOutcome::NotWaiting,
        Err(StoryGateError::NotRevising) => StoryAnswerOutcome::NotRevising,
        Err(StoryGateError::FeedbackMissing) => StoryAnswerOutcome::FeedbackMissing,
        Err(StoryGateError::StoryChanged) => StoryAnswerOutcome::StoryChanged,
        Err(StoryGateError::EmptyLine(_) | StoryGateError::EmptyVisualDescription(_)) => {
            StoryAnswerOutcome::EmptyText
        }
        Err(StoryGateError::Studio(error)) => return Err(internal(error)),
    })
}

/// Spoken words in `text`.
pub fn word_count(text: &str) -> u32 {
    u32::try_from(text.split_whitespace().count()).unwrap_or(u32::MAX)
}

/// `0:58`
pub fn clock(ms: u32) -> String {
    let seconds = (ms + 500) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// `4.2s`
pub fn seconds(ms: u32) -> String {
    format!("{:.1}s", f64::from(ms) / 1000.0)
}

/// Between Studio's Story Gate types and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{CastMember, CastRole, StoryGateState, StoryReview};

    use super::{
        CastView, CharacterKind, CheckTone, CheckView, GateStateView, LineView, SceneView,
        StoryGateView,
    };

    fn kind(member: &CastMember) -> CharacterKind {
        match member.role {
            CastRole::Narrator => CharacterKind::Narrator,
            CastRole::Recurring(_) => CharacterKind::Recurring,
            CastRole::New => CharacterKind::New,
        }
    }

    /// Who speaks a Line of `character` (`None` for the Narrator).
    fn character_kind(cast: &[CastMember], character: Option<&str>) -> CharacterKind {
        let Some(name) = character else {
            return CharacterKind::Narrator;
        };
        cast.iter()
            .find(|member| {
                member
                    .name
                    .as_deref()
                    .is_some_and(|other| other.trim().eq_ignore_ascii_case(name.trim()))
            })
            .map_or(CharacterKind::New, kind)
    }

    pub fn view(review: StoryReview) -> StoryGateView {
        let checks = &review.checks;
        let template = &checks.story_template;
        let played: Vec<&str> = template
            .beats
            .iter()
            .filter(|beat| beat.present)
            .map(|beat| beat.name.as_str())
            .collect();
        let missing: Vec<String> = template
            .beats
            .iter()
            .filter(|beat| !beat.present && !beat.optional)
            .map(|beat| format!("Beat {} tidak ada", beat.name))
            .collect();
        let story_template = CheckView {
            tone: if template.passed() {
                CheckTone::Passed
            } else {
                CheckTone::Warning
            },
            value: if played.is_empty() {
                "Tidak ada beat".to_owned()
            } else {
                played.join(" · ")
            },
            details: missing
                .into_iter()
                .chain((!template.in_order).then(|| "Urutan beat tidak sesuai".to_owned()))
                .collect(),
        };
        let edited = |value: String, edited_after: bool| {
            if edited_after {
                format!("{value} · sebelum diedit")
            } else {
                value
            }
        };
        let (content_rules, factual_claims) = match &checks.content {
            None => {
                let pending = || CheckView {
                    tone: CheckTone::Pending,
                    value: "Belum diperiksa".to_owned(),
                    details: Vec::new(),
                };
                (pending(), pending())
            }
            Some(content) => {
                let rules = match content.rule_violations.len() {
                    0 => CheckView {
                        tone: CheckTone::Passed,
                        value: edited("Tidak ada pelanggaran".into(), content.edited_after),
                        details: Vec::new(),
                    },
                    n => CheckView {
                        tone: CheckTone::Warning,
                        value: edited(format!("{n} pelanggaran"), content.edited_after),
                        details: content.rule_violations.clone(),
                    },
                };
                let unsupported: Vec<String> = content
                    .factual_claims
                    .iter()
                    .filter(|claim| !claim.supported)
                    .map(|claim| claim.claim.clone())
                    .collect();
                let claims = match (content.factual_claims.len(), unsupported.len()) {
                    (0, _) => CheckView {
                        tone: CheckTone::Neutral,
                        value: edited("Tidak ada — cerita fiksi".into(), content.edited_after),
                        details: Vec::new(),
                    },
                    (n, 0) => CheckView {
                        tone: CheckTone::Passed,
                        value: edited(format!("{n} klaim, semua bersumber"), content.edited_after),
                        details: Vec::new(),
                    },
                    (_, n) => CheckView {
                        tone: CheckTone::Warning,
                        value: edited(format!("{n} klaim tanpa sumber"), content.edited_after),
                        details: unsupported,
                    },
                };
                (rules, claims)
            }
        };
        let state = match review.state {
            StoryGateState::Writing => GateStateView::Writing,
            StoryGateState::Waiting => GateStateView::Waiting,
            StoryGateState::Revising { revision, feedback } => {
                GateStateView::Revising { revision, feedback }
            }
            StoryGateState::Approved => GateStateView::Approved,
            StoryGateState::Rejected => GateStateView::Rejected,
            StoryGateState::Failed => GateStateView::Failed,
        };
        StoryGateView {
            id: review.production.get(),
            idea: review.idea,
            dry_run: review.dry_run,
            state,
            revisions: review.revisions,
            title: review.title,
            aspect_ratio: review.format.aspect_ratio.to_string(),
            target_seconds: review.format.duration_seconds,
            word_budget: checks.word_budget.budget,
            ms_per_word: 60_000 / review.language.words_per_minute().max(1),
            narrator: review.narrator,
            voices: {
                let mut voices: Vec<Option<&str>> = review
                    .cast
                    .iter()
                    .map(|member| member.voice.as_ref().map(|voice| voice.id.as_str()))
                    .collect();
                voices.sort_unstable();
                voices.dedup();
                u32::try_from(voices.len()).unwrap_or(u32::MAX)
            },
            cast: review
                .cast
                .iter()
                .map(|member| CastView {
                    kind: kind(member),
                    name: member.name.clone().unwrap_or_else(|| "Narator".to_owned()),
                    voice: member.voice.as_ref().map(|voice| voice.name.clone()),
                })
                .collect(),
            scenes: review
                .scenes
                .into_iter()
                .map(|scene| SceneView {
                    id: scene.id.get(),
                    heading: match (scene.beat, scene.title.trim()) {
                        (Some(beat), "") => beat,
                        (Some(beat), title) => format!("{beat} · {title}"),
                        (None, "") => "Scene".to_owned(),
                        (None, title) => title.to_owned(),
                    },
                    visual_description: scene.visual_description,
                    lines: scene
                        .lines
                        .into_iter()
                        .map(|line| LineView {
                            id: line.id.get(),
                            kind: character_kind(&review.cast, line.character.as_deref()),
                            character: line.character.unwrap_or_else(|| "Narator".to_owned()),
                            text: line.text,
                            delivery: line.delivery.unwrap_or_default(),
                        })
                        .collect(),
                })
                .collect(),
            story_template,
            content_rules,
            factual_claims,
            spent: review.spent.to_string(),
            video_budget: review.video_budget.to_string(),
        }
    }
}
