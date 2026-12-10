//! The Coded Scenes gate from the browser (S9-03): the server functions that
//! load a coded Production's Scenes (each with a signed preview URL and its
//! voices) and approve the set, and the plain data they exchange. Studio
//! decides; this module only translates.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The Coded Scenes gate screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodedScenesView {
    pub id: i64,
    pub idea: String,
    /// The Production waits at the gate.
    pub at_gate: bool,
    /// The pipeline strip: label and step state (`done`, `waiting`, ...).
    pub pipeline: Vec<(String, String)>,
    /// `9:16` or `16:9`: the shape of the live Scene.
    pub aspect_ratio: String,
    /// `0:52`
    pub voiced: String,
    /// `5 · 1 Title Card`
    pub scene_summary: String,
    /// `1080×1920 · 30 fps · setelah disetujui`
    pub final_render: String,
    /// The Production's automatic Claude calls against its limit
    /// (`15 / 30`; just the count in a Dry Run, which has no limit).
    pub calls_summary: String,
    /// The limit the Operator's revisions do not count against (`30`), for
    /// the Revision Panel's hint.
    pub call_limit: Option<u32>,
    /// A Scene is being revised, written again or made a Title Card: the
    /// page checks back, and the gate cannot be approved.
    pub revising: bool,
    pub scenes: Vec<CodedSceneView>,
}

/// One row of the Scenes Panel, and what the live frame plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodedSceneView {
    pub scene_id: i64,
    pub number: u32,
    pub title: String,
    /// `0:09`
    pub duration: String,
    pub seconds: f64,
    /// Made as a flagged Title Card.
    pub title_card: bool,
    /// Its Coded Scene is made, so it can be played.
    pub ready: bool,
    /// The on-screen words, for the row's thumbnail.
    pub words: Vec<String>,
    /// The signed URL of the Scene's page (valid for an hour, no cookie).
    pub preview_url: Option<String>,
    /// The Scene's voiced Lines, played by the page next to the frame.
    pub audio_url: Option<String>,
    /// Every Claude call the Scene took (`5 panggilan`).
    pub calls: u32,
    /// What the row says under the title: why it is a Title Card, or the
    /// change being made.
    pub note: Option<String>,
    /// A change is being made to it now.
    pub revising: bool,
    /// It was revised or written again, and passed.
    pub revised: bool,
    /// The Operator's changes, oldest first.
    pub history: Vec<RevisionView>,
}

/// One line of a Scene's revision history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevisionView {
    /// WIB, `10:42`
    pub time: String,
    /// `Revisi 1 · "teks judul lebih besar"`
    pub what: String,
    /// `Lolos QC`, `Title Card`, `Gagal`, or `Sedang dikerjakan…`
    pub result: String,
    pub tone: ResultTone,
}

/// The colour of a history line's result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResultTone {
    Success,
    Warning,
    Danger,
    Muted,
}

/// How the gate took the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodedAnswer {
    Accepted,
    /// The Production is not (or no longer) waiting at the gate.
    NotAtGate,
    NotFound,
    /// A Scene of the Production is being changed already.
    Revising,
    /// The Scene is not in the Production, or has no Coded Scene yet.
    SceneNotFound,
    /// A revision needs an instruction.
    EmptyInstruction,
}

impl CodedAnswer {
    /// What to tell the Operator when the answer was not taken.
    pub fn message(self) -> Option<&'static str> {
        match self {
            CodedAnswer::Accepted => None,
            CodedAnswer::NotAtGate => Some("Produksi ini tidak sedang menunggu Coded Scenes Gate."),
            CodedAnswer::NotFound => Some("Produksi ini tidak ada."),
            CodedAnswer::Revising => {
                Some("Sebuah Scene sedang dikerjakan. Tunggu sampai selesai, lalu coba lagi.")
            }
            CodedAnswer::SceneNotFound => Some("Scene ini belum punya Coded Scene."),
            CodedAnswer::EmptyInstruction => Some("Tulis dulu instruksi revisinya."),
        }
    }
}

/// The gate of the Production `id`; `None` when it does not exist or makes
/// generated visuals.
#[server(endpoint = "coded-scenes/load")]
pub async fn load_coded_scenes(id: i64) -> Result<Option<CodedScenesView>, ServerFnError> {
    let studio = studio()?;
    let Some(gate) = studio
        .coded_scenes_gate(id.into())
        .await
        .map_err(internal)?
    else {
        return Ok(None);
    };
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(convert::view(&studio, gate, &production)))
}

/// *Setujui semua & render*: `POST /api/coded-scenes/approve`.
#[server(endpoint = "coded-scenes/approve")]
pub async fn approve_coded_scenes(production: i64) -> Result<CodedAnswer, ServerFnError> {
    use studio::CodedScenesGateError;

    match studio()?.approve_coded_scenes(production.into()).await {
        Ok(()) => Ok(CodedAnswer::Accepted),
        Err(CodedScenesGateError::NotAtGate) => Ok(CodedAnswer::NotAtGate),
        Err(CodedScenesGateError::Revising) => Ok(CodedAnswer::Revising),
        Err(CodedScenesGateError::ProductionNotFound) => Ok(CodedAnswer::NotFound),
        Err(CodedScenesGateError::Studio(error)) => Err(internal(error)),
    }
}

/// How the Operator changes one Scene.
#[cfg(feature = "ssr")]
fn change_answer(
    result: Result<(), studio::CodedSceneChangeError>,
) -> Result<CodedAnswer, ServerFnError> {
    use studio::CodedSceneChangeError as Error;

    match result {
        Ok(()) => Ok(CodedAnswer::Accepted),
        Err(Error::NotAtGate) => Ok(CodedAnswer::NotAtGate),
        Err(Error::ProductionNotFound) => Ok(CodedAnswer::NotFound),
        Err(Error::SceneNotFound) => Ok(CodedAnswer::SceneNotFound),
        Err(Error::Revising) => Ok(CodedAnswer::Revising),
        Err(Error::EmptyInstruction) => Ok(CodedAnswer::EmptyInstruction),
        Err(Error::Studio(error)) => Err(internal(error)),
    }
}

/// *Kirim revisi*: `POST /api/coded-scenes/revise`. Claude changes only
/// this Scene as `instruction` says; the Scene is checked again.
#[server(endpoint = "coded-scenes/revise")]
pub async fn revise_coded_scene(
    production: i64,
    scene: i64,
    instruction: String,
) -> Result<CodedAnswer, ServerFnError> {
    change_answer(
        studio()?
            .revise_coded_scene(production.into(), scene.into(), &instruction)
            .await,
    )
}

/// *Tulis ulang dari Brief*: `POST /api/coded-scenes/regenerate`.
#[server(endpoint = "coded-scenes/regenerate")]
pub async fn regenerate_coded_scene(
    production: i64,
    scene: i64,
) -> Result<CodedAnswer, ServerFnError> {
    change_answer(
        studio()?
            .regenerate_coded_scene(production.into(), scene.into())
            .await,
    )
}

/// *Jadikan Title Card*: `POST /api/coded-scenes/title-card`.
#[server(endpoint = "coded-scenes/title-card")]
pub async fn make_coded_title_card(
    production: i64,
    scene: i64,
) -> Result<CodedAnswer, ServerFnError> {
    change_answer(
        studio()?
            .make_coded_title_card(production.into(), scene.into())
            .await,
    )
}

/// Between Studio's gate and the browser's view.
#[cfg(feature = "ssr")]
mod convert {
    use std::time::Duration;

    use studio::{
        CodedRevision, CodedRevisionKind, CodedRevisionOutcome, CodedSceneState, CodedScenesGate,
        Production, Studio,
    };

    use super::{CodedSceneView, CodedScenesView, ResultTone, RevisionView};
    use crate::productions::media_url;

    /// The Brief's idea without a leading `Scene 3:` (the row shows the
    /// number itself).
    fn short_title(title: &str, number: u32) -> String {
        let prefix = format!("Scene {number}:");
        title
            .strip_prefix(&prefix)
            .unwrap_or(title)
            .trim()
            .to_owned()
    }

    /// `0:09`
    fn clock(duration: Duration) -> String {
        let seconds = (duration.as_millis() + 500) / 1000;
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    /// `Revisi 1 · "teks judul lebih besar"`
    fn history(revisions: &[CodedRevision]) -> Vec<RevisionView> {
        let mut revised = 0;
        revisions
            .iter()
            .map(|revision| {
                let what = match revision.kind {
                    CodedRevisionKind::Revise => {
                        revised += 1;
                        format!(
                            "Revisi {revised} · \"{}\"",
                            revision.instruction.as_deref().unwrap_or_default()
                        )
                    }
                    CodedRevisionKind::Regenerate => "Tulis ulang dari Brief".to_owned(),
                    CodedRevisionKind::TitleCard => "Jadikan Title Card".to_owned(),
                };
                let (result, tone) = match (&revision.outcome, &revision.verdict) {
                    (None, _) => ("Sedang dikerjakan…".to_owned(), ResultTone::Muted),
                    (Some(CodedRevisionOutcome::Ready), verdict) => (
                        verdict.clone().unwrap_or_else(|| "Lolos QC".into()),
                        ResultTone::Success,
                    ),
                    (Some(CodedRevisionOutcome::TitleCard), verdict) => (
                        match verdict {
                            Some(reason) => format!("Title Card · {reason}"),
                            None => "Title Card".to_owned(),
                        },
                        ResultTone::Warning,
                    ),
                    (Some(CodedRevisionOutcome::Failed), verdict) => (
                        format!(
                            "Gagal · {}",
                            verdict.as_deref().unwrap_or("Scene tidak berubah")
                        ),
                        ResultTone::Danger,
                    ),
                };
                RevisionView {
                    time: studio::wib_clock(revision.at),
                    what,
                    result,
                    tone,
                }
            })
            .collect()
    }

    pub fn view(
        studio: &Studio,
        gate: CodedScenesGate,
        production: &Production,
    ) -> CodedScenesView {
        let id = gate.production.get();
        let (width, height) = gate.aspect_ratio.frame_size();
        let title_cards = gate.scenes.iter().filter(|scene| scene.title_card).count();
        let scene_summary = match title_cards {
            0 => gate.scenes.len().to_string(),
            count => format!("{} · {count} Title Card", gate.scenes.len()),
        };
        CodedScenesView {
            id,
            idea: gate.idea,
            at_gate: gate.at_gate,
            pipeline: crate::productions::pipeline_strip(production),
            aspect_ratio: gate.aspect_ratio.to_string(),
            voiced: clock(gate.voiced),
            scene_summary,
            final_render: format!("{width}×{height} · 30 fps · setelah disetujui"),
            calls_summary: match gate.call_limit {
                Some(limit) => format!("{} / {limit}", gate.automatic_calls),
                None => gate.automatic_calls.to_string(),
            },
            call_limit: gate.call_limit,
            revising: gate.revising,
            scenes: gate
                .scenes
                .iter()
                .map(|scene| CodedSceneView {
                    scene_id: scene.id.get(),
                    number: scene.number,
                    title: short_title(&scene.title, scene.number),
                    duration: clock(scene.duration),
                    seconds: scene.duration.as_secs_f64(),
                    title_card: scene.title_card,
                    ready: scene.ready,
                    words: scene.words.clone(),
                    preview_url: scene
                        .ready
                        .then(|| studio.scene_preview_path(gate.production, scene.id)),
                    audio_url: scene.audio.as_deref().map(|key| media_url(id, key)),
                    calls: scene.calls,
                    note: match (&scene.note, scene.title_card) {
                        _ if scene.revising => {
                            scene
                                .revisions
                                .last()
                                .map(|revision| match &revision.instruction {
                                    Some(instruction) => format!("Merevisi: \"{instruction}\""),
                                    None => format!("{}…", revision.kind.label()),
                                })
                        }
                        (Some(note), true) => Some(note.clone()),
                        _ => None,
                    },
                    revising: scene.revising,
                    revised: scene.state == CodedSceneState::Ready
                        && scene
                            .revisions
                            .iter()
                            .any(|revision| revision.outcome == Some(CodedRevisionOutcome::Ready)),
                    history: history(&scene.revisions),
                })
                .collect(),
        }
    }
}
