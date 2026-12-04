//! A Niche's Review Gate settings from the browser: the server functions
//! behind the Niche Editor's *Review Gate* tab (S2-04) and the plain data
//! they exchange. Studio decides; this module only translates for the
//! browser.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::niches::{NICHES_PATH, NicheFieldError};

/// The *Review Gate* tab of the Niche `id`.
pub fn review_gates_path(id: i64) -> String {
    format!("{NICHES_PATH}/{id}/review-gate")
}

/// The tab's settings, as the browser edits them. The numbers stay text
/// until the server reads them, so a wrong entry comes back as a field
/// error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewGatesForm {
    pub idea_autopilot: bool,
    pub story_autopilot: bool,
    pub storyboard_autopilot: bool,
    /// Days, e.g. `7`.
    pub idea_backlog_days: String,
    /// 0–100, e.g. `40`.
    pub novelty_threshold: String,
}

/// What the tab needs to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewGatesEditorData {
    pub niche_name: String,
    pub form: ReviewGatesForm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveReviewGatesOutcome {
    Saved,
    Invalid(Vec<NicheFieldError>),
    NotFound,
}

#[server(endpoint = "niche/review-gates/load")]
pub async fn load_review_gates(id: i64) -> Result<Option<ReviewGatesEditorData>, ServerFnError> {
    let Some(niche) = studio()?.niche(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(ReviewGatesEditorData {
        niche_name: niche.settings.name,
        form: convert::to_form(&niche.review_gates),
    }))
}

#[server(endpoint = "niche/review-gates/save", input = Json)]
pub async fn save_review_gates(
    id: i64,
    form: ReviewGatesForm,
) -> Result<SaveReviewGatesOutcome, ServerFnError> {
    use studio::SaveNicheError;

    let settings = match convert::from_form(&form) {
        Ok(settings) => settings,
        Err(errors) => return Ok(SaveReviewGatesOutcome::Invalid(errors)),
    };
    match studio()?.edit_review_gates(id.into(), settings).await {
        Ok(()) => Ok(SaveReviewGatesOutcome::Saved),
        Err(SaveNicheError::NotFound) => Ok(SaveReviewGatesOutcome::NotFound),
        Err(SaveNicheError::Invalid(problems)) => Ok(SaveReviewGatesOutcome::Invalid(
            problems
                .iter()
                .map(crate::niches::convert::field_error)
                .collect(),
        )),
        Err(SaveNicheError::Studio(error)) => Err(internal(error)),
    }
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Review Gate settings request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Review Gate settings and the browser's form.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{GateMode, ReviewGateSettings};

    use super::{NicheFieldError, ReviewGatesForm};

    fn autopilot(mode: GateMode) -> bool {
        mode == GateMode::Autopilot
    }

    fn mode(autopilot: bool) -> GateMode {
        if autopilot {
            GateMode::Autopilot
        } else {
            GateMode::Manual
        }
    }

    pub fn to_form(settings: &ReviewGateSettings) -> ReviewGatesForm {
        ReviewGatesForm {
            idea_autopilot: autopilot(settings.idea),
            story_autopilot: autopilot(settings.story),
            storyboard_autopilot: autopilot(settings.storyboard),
            idea_backlog_days: settings.idea_backlog_days.to_string(),
            novelty_threshold: settings.novelty_threshold.to_string(),
        }
    }

    /// The settings, or the fields that are not whole numbers. Ranges are
    /// Studio's to check.
    pub fn from_form(form: &ReviewGatesForm) -> Result<ReviewGateSettings, Vec<NicheFieldError>> {
        let days = form.idea_backlog_days.trim().parse::<u16>();
        let threshold = form.novelty_threshold.trim().parse::<u8>();
        let (Ok(idea_backlog_days), Ok(novelty_threshold)) = (days.clone(), threshold.clone())
        else {
            let mut errors = Vec::new();
            if days.is_err() {
                errors.push(NicheFieldError::IdeaBacklogDays);
            }
            if threshold.is_err() {
                errors.push(NicheFieldError::NoveltyThreshold);
            }
            return Err(errors);
        };
        Ok(ReviewGateSettings {
            idea: mode(form.idea_autopilot),
            story: mode(form.story_autopilot),
            storyboard: mode(form.storyboard_autopilot),
            idea_backlog_days,
            novelty_threshold,
        })
    }
}
