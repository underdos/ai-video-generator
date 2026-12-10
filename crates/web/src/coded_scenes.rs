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
}

/// How the gate took the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodedAnswer {
    Accepted,
    /// The Production is not (or no longer) waiting at the gate.
    NotAtGate,
    NotFound,
}

impl CodedAnswer {
    /// What to tell the Operator when the answer was not taken.
    pub fn message(self) -> Option<&'static str> {
        match self {
            CodedAnswer::Accepted => None,
            CodedAnswer::NotAtGate => Some("Produksi ini tidak sedang menunggu Coded Scenes Gate."),
            CodedAnswer::NotFound => Some("Produksi ini tidak ada."),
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
        Err(CodedScenesGateError::ProductionNotFound) => Ok(CodedAnswer::NotFound),
        Err(CodedScenesGateError::Studio(error)) => Err(internal(error)),
    }
}

/// Between Studio's gate and the browser's view.
#[cfg(feature = "ssr")]
mod convert {
    use std::time::Duration;

    use studio::{CodedScenesGate, Production, Studio};

    use super::{CodedSceneView, CodedScenesView};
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
                })
                .collect(),
        }
    }
}
