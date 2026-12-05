//! The Quality Check per Scene from the browser (S4-03 `X0x1s`, US 73–75):
//! what the Production detail page shows of each Scene's check, and the
//! Operator's answer when an Animated Still failed it. Studio decides; this
//! module only translates for the browser.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

/// The *Quality Check per Scene* card (`yghNi`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityCheckView {
    /// `Claude vision · maks 3 percobaan`
    pub meta: String,
    pub scenes: Vec<SceneQualityView>,
    /// The failed Animated Still the Production waits at.
    pub pause: Option<QualityPauseView>,
}

/// One Scene's row (`iLOXg`, ...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneQualityView {
    pub number: u32,
    /// `S1 · Motion Clip`
    pub title: String,
    /// What the check said: its summary, the reasons of failed attempts
    /// (`#1 tangan cacat · #2 teks terbalik`), or the Downgrade.
    pub why: Option<String>,
    /// The Scene was Downgraded (the reason is shown as a warning).
    pub downgraded: bool,
    /// `Lolos`, `Percobaan 2/3`, `Di-Downgrade`, `Gagal`, `Diterima`,
    /// `Menunggu`.
    pub badge: String,
    pub tone: QualityTone,
    /// URL of the Scene's still.
    pub still: Option<String>,
}

/// The badge tone of a Scene's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityTone {
    Success,
    Info,
    Warning,
    Danger,
    Neutral,
}

/// An Animated Still failed its Quality Check; the Production waits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityPauseView {
    pub scene: u32,
    /// The last check's reason.
    pub reason: String,
}

/// An answer to a failed Animated Still.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityChoice {
    /// Use it anyway.
    Accept,
    /// Make the still again and check it.
    RegenerateStill,
    Cancel,
}

/// How the answer went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityAnswer {
    Decided,
    /// It no longer waits at a failed Quality Check.
    NotPaused,
}

/// The answer to a failed Animated Still: `POST /api/production/quality`
/// (Json `{id, choice}`).
#[server(endpoint = "production/quality", input = Json)]
pub async fn decide_quality_check(
    id: i64,
    choice: QualityChoice,
) -> Result<QualityAnswer, ServerFnError> {
    use studio::{QualityDecision, QualityDecisionError};

    let decision = match choice {
        QualityChoice::Accept => QualityDecision::Accept,
        QualityChoice::RegenerateStill => QualityDecision::RegenerateStill,
        QualityChoice::Cancel => QualityDecision::Cancel,
    };
    let studio = use_context::<studio::Studio>()
        .ok_or_else(|| ServerFnError::new("Studio is not available"))?;
    match studio.decide_quality_check(id.into(), decision).await {
        Ok(()) => Ok(QualityAnswer::Decided),
        Err(QualityDecisionError::ProductionNotFound | QualityDecisionError::NotPaused) => {
            Ok(QualityAnswer::NotPaused)
        }
        Err(QualityDecisionError::Studio(error)) => {
            tracing::error!(%error, "Quality Check decision failed");
            Err(ServerFnError::new("Terjadi kesalahan di server."))
        }
    }
}

/// Between Studio's Quality Check report and the browser's.
#[cfg(feature = "ssr")]
pub(crate) mod convert {
    use studio::{QualityCheckReport, QualityStatus, VisualKind};

    use super::{QualityCheckView, QualityPauseView, QualityTone, SceneQualityView};
    use crate::productions::media_url;

    pub fn view(production: i64, report: QualityCheckReport) -> QualityCheckView {
        let max = report.max_attempts;
        let scenes = report
            .scenes
            .into_iter()
            .map(|scene| {
                let kind = match scene.visual_kind {
                    VisualKind::MotionClip => "Motion Clip",
                    VisualKind::AnimatedStill => "Animated Still",
                };
                let numbered = || {
                    (!scene.reasons.is_empty()).then(|| {
                        scene
                            .reasons
                            .iter()
                            .enumerate()
                            .map(|(index, reason)| format!("#{} {reason}", index + 1))
                            .collect::<Vec<_>>()
                            .join(" · ")
                    })
                };
                let (badge, tone, why, downgraded) = match scene.status {
                    QualityStatus::Waiting => {
                        ("Menunggu".to_owned(), QualityTone::Neutral, None, false)
                    }
                    QualityStatus::Retrying { attempt } => (
                        format!("Percobaan {attempt}/{max}"),
                        QualityTone::Info,
                        numbered(),
                        false,
                    ),
                    QualityStatus::Passed => (
                        "Lolos".to_owned(),
                        QualityTone::Success,
                        scene.note.clone(),
                        false,
                    ),
                    QualityStatus::Downgraded { attempts } => (
                        "Di-Downgrade".to_owned(),
                        QualityTone::Warning,
                        Some(format!("Motion Clip gagal QC {attempts}× → Animated Still")),
                        true,
                    ),
                    QualityStatus::Failed => {
                        ("Gagal".to_owned(), QualityTone::Danger, numbered(), false)
                    }
                    QualityStatus::Accepted => (
                        "Diterima".to_owned(),
                        QualityTone::Neutral,
                        Some("Dipakai meski gagal QC (keputusan Anda)".to_owned()),
                        false,
                    ),
                };
                SceneQualityView {
                    number: scene.number,
                    title: format!("S{} · {kind}", scene.number),
                    why,
                    downgraded,
                    badge,
                    tone,
                    still: scene.still.as_deref().map(|key| media_url(production, key)),
                }
            })
            .collect();
        QualityCheckView {
            meta: format!("Claude vision · maks {max} percobaan"),
            scenes,
            pause: report.pause.map(|pause| QualityPauseView {
                scene: pause.scene,
                reason: pause.reasons.last().cloned().unwrap_or_default(),
            }),
        }
    }
}
