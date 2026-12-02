//! Productions from the browser: the server functions behind *Produksi
//! Baru* (S1-10) and the Production detail page (S1-14), and the plain data
//! they exchange. Studio decides; this module only translates.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

/// The *Produksi Baru* modal, over the Production list.
pub const NEW_PRODUCTION_PATH: &str = "/produksi/baru";
/// The Production list.
pub const PRODUCTIONS_PATH: &str = "/";

/// The detail page of the Production `id`.
pub fn production_path(id: i64) -> String {
    format!("/produksi/{id}")
}

/// The Storyboard Gate of the Production `id`.
pub fn storyboard_path(id: i64) -> String {
    format!("/produksi/{id}/storyboard")
}

/// The Axum route that serves a Production's recorded files.
pub const MEDIA_ROUTE: &str = "/media/produksi/{id}/{*key}";

/// The URL of the file `key` (an asset key such as `scene-12/still.png`) of
/// the Production `id`.
pub fn media_url(id: i64, key: &str) -> String {
    format!("/media/produksi/{id}/{key}")
}

/// A Niche the modal offers, with the defaults a Production inherits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheChoice {
    pub id: i64,
    pub name: String,
    pub aspect_ratio: String,
    pub duration_seconds: u32,
    /// Dollars, e.g. `3.00`.
    pub video_budget: String,
}

/// The modal's form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProductionForm {
    pub niche_id: i64,
    /// Research trends for the Idea instead of taking `idea`.
    #[serde(default)]
    pub research: bool,
    pub idea: String,
    /// Whether the Format and budget below override the Niche's defaults.
    pub override_format: bool,
    pub aspect_ratio: String,
    pub duration_seconds: u32,
    /// Dollars as typed.
    pub video_budget: String,
    pub dry_run: bool,
}

/// A field the modal marks as wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductionFieldError {
    Niche,
    Idea,
    AspectRatio,
    Duration,
    VideoBudget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartProductionOutcome {
    Started { id: i64 },
    Invalid(Vec<ProductionFieldError>),
}

/// The Production detail page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionView {
    pub id: i64,
    pub idea: String,
    pub niche_name: String,
    /// `9:16 · 60 dtk`
    pub format_label: String,
    pub dry_run: bool,
    /// `queued`, `running`, `waiting`, `done`, or `failed`.
    pub status: String,
    /// `HH:MM` (UTC).
    pub started_at: String,
    /// The step the Production is at.
    pub current_step: String,
    pub steps: Vec<StepView>,
    pub error: Option<String>,
    /// `$0.84`
    pub spent: String,
    /// `$3.00`
    pub video_budget: String,
    /// Share of the Video Budget spent, 0–100.
    pub budget_percent: u32,
    /// Spending per capability: label and amount.
    pub spending: Vec<(String, String)>,
    pub activity: Vec<ActivityView>,
    /// Voicing, once the Production has a Story.
    pub voicing: Option<VoicingView>,
}

/// How far voicing is (US 51, 55).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicingView {
    pub voiced_lines: u32,
    pub lines: u32,
}

impl VoicingView {
    /// Share of the Lines voiced, 0–100.
    pub fn percent(&self) -> u32 {
        (self.voiced_lines * 100)
            .checked_div(self.lines)
            .unwrap_or(0)
            .min(100)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepView {
    /// `idea`, `story`, `voices`, ...
    pub slug: String,
    /// `pending`, `running`, `waiting`, `done`, or `failed`.
    pub state: String,
    pub detail: Option<String>,
    /// `HH:MM` (UTC) the step finished.
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityView {
    /// `HH:MM:SS` (UTC).
    pub time: String,
    pub message: String,
}

/// The step's title as the pipeline list shows it in `state`.
pub fn step_title(slug: &str, state: &str) -> &'static str {
    match (slug, state) {
        ("idea", "done") => "Idea dipilih",
        ("idea", "waiting") => "Idea Gate",
        ("idea", "running") => "Riset tren",
        ("idea", _) => "Idea",
        ("story", "done") => "Story disetujui",
        ("story", "running") => "Menulis Story",
        ("story", "waiting") => "Story Gate",
        ("story", "failed") => "Story",
        ("story", _) => "Story",
        ("voices", "done") => "Suara dibuat",
        ("voices", "running") => "Membuat suara",
        ("voices", _) => "Suara",
        ("storyboard", "done") => "Storyboard disetujui",
        ("storyboard", "running") => "Membuat Storyboard",
        ("storyboard", "waiting") => "Storyboard Gate",
        ("storyboard", _) => "Storyboard",
        ("visuals", "running") => "Membuat visual",
        ("visuals", "done") => "Visual dibuat",
        ("visuals", _) => "Visual Scene",
        ("music", _) => "Background Music",
        ("assembly", "running") => "Menggabungkan video",
        ("assembly", _) => "Penggabungan",
        ("publish_kit", _) => "Publish Kit",
        _ => "Langkah",
    }
}

/// `Berjalan`, `Selesai`, ... plus ` · Dry Run` for a Dry Run.
pub fn status_label(status: &str, dry_run: bool) -> String {
    let label = match status {
        "queued" => "Antre",
        "running" => "Berjalan",
        "waiting" => "Menunggu review",
        "done" => "Selesai",
        "failed" => "Gagal",
        "rejected" => "Ditolak",
        _ => "—",
    };
    if dry_run {
        format!("{label} · Dry Run")
    } else {
        label.to_owned()
    }
}

/// *Produksi Baru*: `POST /api/production/choices`. The Niches to choose
/// from, oldest first.
#[server(endpoint = "production/choices")]
pub async fn new_production_choices() -> Result<Vec<NicheChoice>, ServerFnError> {
    let niches = studio()?.niches().await.map_err(internal)?;
    Ok(niches
        .into_iter()
        .map(|niche| NicheChoice {
            id: niche.id.get(),
            name: niche.settings.name,
            aspect_ratio: niche.settings.format.aspect_ratio.to_string(),
            duration_seconds: niche.settings.format.duration_seconds,
            video_budget: niche.settings.video_budget.amount(),
        })
        .collect())
}

/// *Mulai Produksi*: `POST /api/production/start` (JSON).
#[server(endpoint = "production/start", input = Json)]
pub async fn start_production(
    form: NewProductionForm,
) -> Result<StartProductionOutcome, ServerFnError> {
    use studio::{Format, StartProduction, StartProductionError, StartResearch, Usd};

    let (format, video_budget) = if form.override_format {
        let Ok(aspect_ratio) = form.aspect_ratio.parse() else {
            return Ok(StartProductionOutcome::Invalid(vec![
                ProductionFieldError::AspectRatio,
            ]));
        };
        // Not a dollar amount counts as $0, which Studio refuses.
        let budget = form.video_budget.parse::<Usd>().unwrap_or_default();
        let format = Format {
            aspect_ratio,
            duration_seconds: form.duration_seconds,
        };
        (Some(format), Some(budget))
    } else {
        (None, None)
    };
    let studio = studio()?;
    let started = if form.research {
        studio
            .start_research(StartResearch {
                niche: form.niche_id.into(),
                format,
                video_budget,
                dry_run: form.dry_run,
            })
            .await
    } else {
        studio
            .start_production(StartProduction {
                niche: form.niche_id.into(),
                idea: form.idea,
                format,
                video_budget,
                dry_run: form.dry_run,
            })
            .await
    };
    match started {
        Ok(id) => Ok(StartProductionOutcome::Started { id: id.get() }),
        Err(StartProductionError::NicheNotFound) => Ok(StartProductionOutcome::Invalid(vec![
            ProductionFieldError::Niche,
        ])),
        Err(StartProductionError::Invalid(problems)) => Ok(StartProductionOutcome::Invalid(
            problems.iter().map(convert::field_error).collect(),
        )),
        Err(StartProductionError::Studio(error)) => Err(internal(error)),
    }
}

/// Production detail: `POST /api/production/load`. `None` when the
/// Production `id` does not exist.
#[server(endpoint = "production/load")]
pub async fn load_production(id: i64) -> Result<Option<ProductionView>, ServerFnError> {
    let studio = studio()?;
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let spending = studio
        .production_spending(id.into())
        .await
        .map_err(internal)?;
    let activity = studio
        .production_activity(id.into())
        .await
        .map_err(internal)?;
    let voicing = studio
        .production_voicing(id.into())
        .await
        .map_err(internal)?;
    let mut view = convert::view(production, &spending, &activity);
    view.voicing = voicing.map(|voicing| VoicingView {
        voiced_lines: voicing.voiced_lines,
        lines: voicing.lines,
    });
    Ok(Some(view))
}

/// The Pipeline Strip (`k3tSzb`) of `production`: each step up to the Final
/// Video, labelled, with its state (`done`, `waiting`, ...). The Publish
/// Kit is not shown.
#[cfg(feature = "ssr")]
pub(crate) fn pipeline_strip(production: &studio::Production) -> Vec<(String, String)> {
    use studio::StepState;

    production
        .steps
        .iter()
        .filter_map(|step| {
            let label = match step.step.slug() {
                "idea" => "Idea",
                "story" => "Story",
                "voices" => "Suara",
                "storyboard" => "Storyboard",
                "visuals" => "Visual",
                "music" => "Musik",
                "assembly" => "Final Video",
                _ => return None,
            };
            let state = match step.state {
                StepState::Pending => "pending",
                StepState::Running => "running",
                StepState::Waiting => "waiting",
                StepState::Done => "done",
                StepState::Failed => "failed",
            };
            Some((label.to_owned(), state.to_owned()))
        })
        .collect()
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Production request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Production types and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{
        Activity, Capability, Cost, Production, ProductionProblem, ProductionStatus, Provider,
        SpendingEntry, StepState,
    };

    use super::{ActivityView, ProductionFieldError, ProductionView, StepView};
    use crate::niches::duration_label;

    pub fn field_error(problem: &ProductionProblem) -> ProductionFieldError {
        match problem {
            ProductionProblem::IdeaMissing => ProductionFieldError::Idea,
            ProductionProblem::DurationOutOfRange { .. } => ProductionFieldError::Duration,
            ProductionProblem::VideoBudgetNotPositive => ProductionFieldError::VideoBudget,
        }
    }

    fn hh_mm(at: time::OffsetDateTime) -> String {
        format!("{:02}:{:02}", at.hour(), at.minute())
    }

    fn status_code(status: ProductionStatus) -> &'static str {
        match status {
            ProductionStatus::Queued => "queued",
            ProductionStatus::Running => "running",
            ProductionStatus::Waiting => "waiting",
            ProductionStatus::Done => "done",
            ProductionStatus::Failed => "failed",
            ProductionStatus::Rejected => "rejected",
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

    fn capability_label(capability: Capability, provider: Provider) -> String {
        let what = match capability {
            Capability::Writing => "Teks",
            Capability::Speech => "Suara",
            Capability::Image => "Still",
            Capability::Music => "Musik",
            Capability::Research => "Riset",
        };
        let who = match provider {
            Provider::Anthropic => "Claude",
            Provider::Fal => "fal.ai",
            Provider::ElevenLabs => "ElevenLabs",
            Provider::YouTube => "YouTube",
        };
        format!("{what} ({who})")
    }

    pub fn view(
        production: Production,
        spending: &[SpendingEntry],
        activity: &[Activity],
    ) -> ProductionView {
        let mut totals: Vec<(String, Cost)> = Vec::new();
        for entry in spending {
            let label = capability_label(entry.charge.capability, entry.charge.provider);
            match totals.iter_mut().find(|(existing, _)| *existing == label) {
                Some((_, total)) => *total += entry.charge.cost,
                None => totals.push((label, entry.charge.cost)),
            }
        }
        let budget_cents = production.video_budget.cents().max(1);
        let budget_percent = (production.spent.cents_rounded() * 100 / budget_cents).clamp(0, 100);
        ProductionView {
            id: production.id.get(),
            idea: if production.idea.is_empty() {
                "Idea dari riset tren".to_owned()
            } else {
                production.idea
            },
            niche_name: production.niche_name,
            format_label: format!(
                "{} · {}",
                production.format.aspect_ratio,
                duration_label(production.format.duration_seconds)
            ),
            dry_run: production.dry_run,
            status: status_code(production.status).to_owned(),
            started_at: hh_mm(production.created_at),
            current_step: production.step.slug().to_owned(),
            steps: production
                .steps
                .into_iter()
                .map(|step| StepView {
                    slug: step.step.slug().to_owned(),
                    state: state_code(step.state).to_owned(),
                    detail: step.detail,
                    finished_at: step.finished_at.map(hh_mm),
                })
                .collect(),
            error: production.error,
            spent: production.spent.to_string(),
            video_budget: production.video_budget.to_string(),
            budget_percent: u32::try_from(budget_percent).unwrap_or(0),
            spending: totals
                .into_iter()
                .map(|(label, cost)| (label, cost.to_string()))
                .collect(),
            activity: activity
                .iter()
                .map(|entry| ActivityView {
                    time: format!(
                        "{:02}:{:02}:{:02}",
                        entry.at.hour(),
                        entry.at.minute(),
                        entry.at.second()
                    ),
                    message: entry.message.clone(),
                })
                .collect(),
            voicing: None,
        }
    }
}
