//! Productions from the browser: the server functions behind the dashboard
//! (S1-09), *Produksi Baru* (S1-10), and the Production detail page (S1-14),
//! and the plain data they exchange. Studio decides; this module only
//! translates.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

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

/// The Coded Scenes gate of the Production `id`.
pub fn coded_scenes_path(id: i64) -> String {
    format!("/produksi/{id}/coded")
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
    /// The Niche's language code (`id`, `en`), for listing voices.
    pub language: String,
    /// The Niche's Narrator voice name, if it chose one.
    pub narrator_voice: Option<String>,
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
    /// An ElevenLabs voice for this Production's Narrator (with the
    /// overrides above); empty keeps the Niche's.
    #[serde(default)]
    pub narrator_voice_id: String,
    #[serde(default)]
    pub narrator_voice_name: String,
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
    /// Held by the Monthly Spending Limit.
    pub paused: bool,
    /// Paused for the Claude subscription's usage limit until this WIB
    /// clock time (`15:01`); it resumes by itself.
    pub claude_paused_until: Option<String>,
    /// `HH:MM` (UTC).
    pub started_at: String,
    /// The step the Production is at.
    pub current_step: String,
    pub steps: Vec<StepView>,
    /// Why and where the Production failed, while it is failed.
    pub failure: Option<FailureView>,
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
    /// One thumbnail per Scene, once the Production has a Story.
    pub scenes: Vec<SceneThumbView>,
    /// The budget decision it waits for (S4-02 `jZt6w`).
    pub budget_pause: Option<BudgetPauseView>,
    /// The Quality Check per Scene (S4-03 `yghNi`), from the Visuals step.
    pub quality_check: Option<crate::quality_check::QualityCheckView>,
    /// Each Coded Scene's state, from the Visuals step of a coded Niche.
    pub coded_scenes: Vec<CodedSceneView>,
    /// The Production waits at the Coded Scenes gate, which has its own
    /// screen.
    pub coded_gate: bool,
    /// The Render step of a coded Production (S9-04 `KuEzO`), once it has
    /// started.
    pub render: Option<RenderView>,
}

/// The Render step of a coded Production: its progress, ratio and
/// resolution (S9-04 `KuEzO`, `tJd5f`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderView {
    /// A Scene is being rendered (or waits for its turn) right now.
    pub active: bool,
    /// Another render holds the one render slot, so this one waits.
    pub waiting: bool,
    /// `Scene 3 dari 5 · frame 162 / 300 · 1080×1920`.
    pub now: String,
    /// The step's line in the pipeline (`Scene 3 dari 5 · 1080p`).
    pub meta: String,
    /// Of the whole render, 0 to 100.
    pub percent: u32,
    pub scenes: Vec<RenderSceneView>,
    /// `5,6× durasi`, once a Scene is rendered.
    pub ratio: Option<String>,
    /// `1080p (di bawah 10×)`.
    pub resolution: String,
    /// `±4 menit`, while Scenes are still to render.
    pub estimate: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderSceneView {
    pub number: u32,
    /// `5,8×`, `54%`, `antre` or `Title Card`.
    pub label: String,
    /// `done`, `active`, `queued` or `title-card`.
    pub state: String,
}

/// How many fixes Claude may make to a Coded Scene (`studio`'s limit).
pub const CODED_MAX_FIXES: u32 = 2;

/// One Coded Scene's row on the Production page (S9-04 `XXDm6` labels): its
/// state, the Claude calls it took, and the reason it became a Title Card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodedSceneView {
    pub number: u32,
    pub title: String,
    /// `Menunggu`, `Menulis`, `Memeriksa`, `Memperbaiki 1/2`, `Siap`,
    /// `Title Card`.
    pub badge: String,
    pub tone: crate::quality_check::QualityTone,
    /// The reasons of the failed checks (`#1 ... · #2 ...`), or the reason
    /// for the Title Card.
    pub why: Option<String>,
    /// It was Downgraded to a Title Card.
    pub title_card: bool,
    /// `3 panggilan Claude`
    pub calls: String,
}

/// The budget decision card (S4-02 `jZt6w`): the numbers and the three
/// options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetPauseView {
    /// `$6.40`: the estimate with every Scene an Animated Still.
    pub estimate: String,
    /// `$5.00`: the Production's Video Budget.
    pub video_budget: String,
    /// `$5.00`: the Niche's default, which a raise leaves alone.
    pub niche_budget: String,
    /// `$1.12`
    pub spent: String,
    /// `0 dari 12`: Scenes still planned as Motion Clips.
    pub motion_clips: String,
    pub scenes: u32,
    /// `$6.50`: the budget *Naikkan budget* sets.
    pub raise_to: String,
    pub raise_to_cents: i64,
    /// Whether any of the Niche's Review Gates is on Autopilot.
    pub autopilot: bool,
}

/// An option of the budget decision card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetChoice {
    /// Raise this Production's Video Budget to `cents`.
    Raise {
        cents: i64,
    },
    BackToStoryGate,
    Cancel,
}

/// How the budget decision went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetAnswer {
    Decided,
    /// It no longer waits for a budget decision.
    NotPaused,
    /// The raise does not cover the estimate.
    BudgetTooLow,
}

/// The failure card of a failed Production (S1-16 `qDEr3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureView {
    /// The failed step: `voices`, `assembly`, ...
    pub step: String,
    /// Its name: `Suara`, `Penggabungan`, ...
    pub step_label: String,
    pub error: String,
    /// `HH:MM:SS` (UTC) it failed.
    pub at: Option<String>,
    /// Automatic retries before it gave up.
    pub retries: u32,
    /// Set when it stopped because a provider's account ran out of credit
    /// (S7-04 `w5YWW`).
    pub out_of_credit: Option<OutOfCreditView>,
}

/// A stop for lack of credit ("Kredit habis", spec #54 US 23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutOfCreditView {
    /// `fal.ai`
    pub provider: String,
    /// The label of the account the refused call used.
    pub account: Option<String>,
    /// The provider's own message.
    pub message: String,
    /// The Scene the step was making, and how many the Story has.
    pub scene: Option<u32>,
    pub scenes: u32,
    /// What the failed step already made, which Coba lagi keeps: `still
    /// yang sudah jadi`, `klip yang sudah jadi`, `yang sudah jadi`.
    pub made: String,
}

impl FailureView {
    /// `Penggabungan gagal setelah 2× percobaan otomatis`, or for lack of
    /// credit `fal.ai: saldo akun “Pribadi” habis`.
    pub fn title(&self) -> String {
        if let Some(credit) = &self.out_of_credit {
            return match &credit.account {
                Some(account) => format!("{}: saldo akun “{account}” habis", credit.provider),
                None => format!("{}: saldo habis", credit.provider),
            };
        }
        match self.retries {
            0 => format!("{} gagal", self.step_label),
            n => format!("{} gagal setelah {n}× percobaan otomatis", self.step_label),
        }
    }

    /// The error box: the error, then `langkah: storyboard · Scene 4 dari
    /// 9 · 09:29:55`.
    pub fn detail(&self) -> String {
        let mut place = vec![format!("langkah: {}", self.step)];
        let error = match &self.out_of_credit {
            Some(credit) => {
                if let Some(scene) = credit.scene {
                    place.push(format!("Scene {scene} dari {}", credit.scenes));
                }
                &credit.message
            }
            None => &self.error,
        };
        place.extend(self.at.clone());
        format!("{error}\n{}", place.join(" · "))
    }

    /// What Coba lagi does.
    pub fn resume_note(&self) -> String {
        let Some(credit) = &self.out_of_credit else {
            return "Coba lagi melanjutkan dari langkah ini. Suara, still, dan visual yang sudah \
                    jadi dipakai ulang — tidak dibuat atau ditagih dua kali."
                .to_owned();
        };
        let made = &credit.made;
        let from = match credit.scene {
            Some(scene) => format!("Scene {scene}"),
            None => format!("langkah {}", self.step_label),
        };
        format!(
            "Isi saldo {}, atau aktifkan akun lain di Pengaturan → API Keys, lalu klik Coba lagi. \
             Produksi lanjut dari {from} — {made} tidak dibuat ulang. Tidak pindah akun atau \
             penyedia sendiri.",
            credit.provider
        )
    }
}

/// A Scene's thumbnail on the detail page's live card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneThumbView {
    /// 1-based.
    pub number: u32,
    /// URL of the Scene's still, once made.
    pub still: Option<String>,
    /// `done` (has its still), `active` (being made), or `pending`.
    pub state: String,
}

/// The dashboard (S1-09).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashboardView {
    pub stats: StatsView,
    /// Every Niche for the filter: id and name.
    pub niches: Vec<(i64, String)>,
    /// Productions of the chosen Niche (all when none), newest first.
    pub rows: Vec<ProductionRowView>,
    /// The banner while the Monthly Spending Limit is reached.
    pub limit_reached: Option<crate::spending::LimitReachedView>,
}

/// The stat tiles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsView {
    pub running: u32,
    /// `1 Dry Run · 2 antre`
    pub running_meta: String,
    pub waiting: u32,
    /// `Story 2 · Storyboard 1`, empty when nothing waits.
    pub waiting_meta: String,
    pub done_this_month: u32,
    /// `+6 dari bulan lalu`
    pub done_meta: String,
    /// Whether this month is ahead of last month.
    pub done_up: bool,
    /// `$42.10`
    pub spent_this_month: String,
    /// The Monthly Spending Limit is reached.
    pub limit_reached: bool,
}

/// One Production in the dashboard list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionRowView {
    pub id: i64,
    pub idea: String,
    pub niche_name: String,
    /// `9:16 · 60 dtk`
    pub format_label: String,
    pub portrait: bool,
    /// `4 mnt lalu`
    pub updated: String,
    /// `queued`, `running`, `waiting`, `done`, `failed`, `rejected`, or
    /// `cancelled`.
    pub status: String,
    pub dry_run: bool,
    /// The step it is at, e.g. `story`.
    pub step: String,
    /// `Membuat suara`, `Menunggu review Story`, ...
    pub progress_label: String,
    /// Share of the pipeline done, 0–100.
    pub percent: u32,
    /// `$0.84`
    pub spent: String,
    /// Held by the Monthly Spending Limit.
    pub paused: bool,
    /// Paused for the Claude subscription's usage limit until this WIB
    /// clock time (`15:01`); it resumes by itself.
    pub claude_paused_until: Option<String>,
    /// URL of the first Scene's still, once made.
    pub thumbnail: Option<String>,
}

/// A status filter on the dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFilter {
    All,
    /// Running or waiting in line.
    Running,
    Waiting,
    Done,
    Failed,
}

impl StatusFilter {
    pub const ALL: [StatusFilter; 5] = [
        StatusFilter::All,
        StatusFilter::Running,
        StatusFilter::Waiting,
        StatusFilter::Done,
        StatusFilter::Failed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StatusFilter::All => "Semua",
            StatusFilter::Running => "Berjalan",
            StatusFilter::Waiting => "Menunggu review",
            StatusFilter::Done => "Selesai",
            StatusFilter::Failed => "Gagal",
        }
    }

    /// Whether a Production with `status` shows under this filter.
    pub fn shows(self, status: &str) -> bool {
        match self {
            StatusFilter::All => true,
            StatusFilter::Running => matches!(status, "running" | "queued"),
            StatusFilter::Waiting => status == "waiting",
            StatusFilter::Done => status == "done",
            StatusFilter::Failed => status == "failed",
        }
    }
}

/// The name of the gate the pipeline step `slug` ends at, if any.
pub fn gate_name(slug: &str) -> Option<&'static str> {
    match slug {
        "idea" => Some("Idea"),
        "story" => Some("Story"),
        "recording" => Some("Recording"),
        "storyboard" => Some("Storyboard"),
        _ => None,
    }
}

/// How long ago something happened, in seconds, as the list shows it.
pub fn ago_label(seconds: i64) -> String {
    match seconds {
        ..60 => "baru saja".to_owned(),
        60..3_600 => format!("{} mnt lalu", seconds / 60),
        3_600..86_400 => format!("{} jam lalu", seconds / 3_600),
        86_400..172_800 => "kemarin".to_owned(),
        _ => format!("{} hari lalu", seconds / 86_400),
    }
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
    /// Automatic retries after failures worth retrying.
    pub retries: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityView {
    /// `HH:MM:SS` (UTC).
    pub time: String,
    pub message: String,
}

/// The step's title as the pipeline list shows it in `state`; otherwise
/// the step's name (`studio::Step::label`, which the browser cannot reach).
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
        ("recording", "done") => "Rekaman selesai",
        ("recording", "waiting") => "Recording Gate",
        ("recording", _) => "Rekaman",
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
        ("render", _) => "Render",
        ("music", _) => "Background Music",
        ("assembly", "running") => "Menggabungkan video",
        ("assembly", _) => "Penggabungan",
        ("publish_kit", _) => "Publish Kit",
        _ => "Langkah",
    }
}

/// `Dijeda · kuota Claude, lanjut pukul 15:01`: a Production waiting for
/// the Claude subscription's usage limit to reset at `at` (WIB).
pub fn claude_pause_label(at: &str) -> String {
    format!("Dijeda · kuota Claude, lanjut pukul {at}")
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
        "cancelled" => "Dibatalkan",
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
            language: niche.settings.language.code().to_owned(),
            narrator_voice: niche.style.narrator_voice.map(|voice| voice.name),
        })
        .collect())
}

/// *Mulai Produksi*: `POST /api/production/start` (JSON).
#[server(endpoint = "production/start", input = Json)]
pub async fn start_production(
    form: NewProductionForm,
) -> Result<StartProductionOutcome, ServerFnError> {
    use studio::{
        Format, NarratorVoice, StartProduction, StartProductionError, StartResearch, Usd,
    };

    let narrator_voice =
        (form.override_format && !form.narrator_voice_id.trim().is_empty()).then(|| {
            NarratorVoice {
                id: form.narrator_voice_id.trim().to_owned(),
                name: form.narrator_voice_name.trim().to_owned(),
            }
        });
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
                narrator_voice: narrator_voice.clone(),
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
                narrator_voice,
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

/// Dashboard: `POST /api/production/dashboard`. The stat tiles, the Niches
/// to filter by, and the Productions of `niche` (every Niche when `None`).
#[server(endpoint = "production/dashboard")]
pub async fn load_dashboard(niche: Option<i64>) -> Result<DashboardView, ServerFnError> {
    let studio = studio()?;
    let stats = studio.production_stats().await.map_err(internal)?;
    let month = studio.monthly_spending().await.map_err(internal)?;
    let niches = studio.niches().await.map_err(internal)?;
    let rows = studio
        .productions(niche.map(studio::NicheId::from))
        .await
        .map_err(internal)?;
    let paused = if month.reached {
        studio
            .productions(None)
            .await
            .map_err(internal)?
            .iter()
            .filter(|row| row.paused)
            .count()
    } else {
        0
    };
    let now = time::OffsetDateTime::now_utc();
    let mut stats = convert::stats(&stats);
    stats.limit_reached = month.reached;
    Ok(DashboardView {
        limit_reached: crate::spending::convert::limit_reached(&month, paused),
        stats,
        niches: niches
            .into_iter()
            .map(|niche| (niche.id.get(), niche.settings.name))
            .collect(),
        rows: rows.into_iter().map(|row| convert::row(row, now)).collect(),
    })
}

/// Production detail: `POST /api/production/load`. `None` when the
/// Production `id` does not exist.
#[server(endpoint = "production/load")]
pub async fn load_production(id: i64) -> Result<Option<ProductionView>, ServerFnError> {
    use studio::{Gate, GateMode};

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
    let storyboard = studio.storyboard(id.into()).await.map_err(internal)?;
    let autopilot = match studio.niche(production.niche).await.map_err(internal)? {
        Some(niche) => [Gate::Idea, Gate::Story, Gate::Storyboard, Gate::CodedScenes]
            .into_iter()
            .any(|gate| niche.review_gates.mode(gate) == GateMode::Autopilot),
        None => false,
    };
    let budget_pause = production
        .budget_pause
        .as_ref()
        .map(|pause| convert::budget_pause(pause, autopilot));
    let mut view = convert::view(production, &spending, &activity);
    view.budget_pause = budget_pause;
    view.voicing = voicing.map(|voicing| VoicingView {
        voiced_lines: voicing.voiced_lines,
        lines: voicing.lines,
    });
    view.scenes = storyboard
        .map(|storyboard| convert::scene_thumbs(id, &view, &storyboard))
        .unwrap_or_default();
    view.coded_gate = studio
        .coded_scenes_gate(id.into())
        .await
        .map_err(internal)?
        .is_some_and(|gate| gate.at_gate);
    view.render = studio
        .render_status(id.into())
        .await
        .map_err(internal)?
        .and_then(|status| convert::render(&status));
    view.quality_check = studio
        .quality_check(id.into())
        .await
        .map_err(internal)?
        .map(|report| crate::quality_check::convert::view(id, report));
    view.coded_scenes = studio
        .coded_scenes(id.into())
        .await
        .map_err(internal)?
        .into_iter()
        .map(convert::coded_scene)
        .collect();
    Ok(Some(view))
}

/// *Coba lagi dari langkah ini*: `POST /api/production/retry`. Puts the
/// failed Production `id` back in line at its failed step; `false` when it
/// does not exist or has not failed.
#[server(endpoint = "production/retry")]
pub async fn retry_production(id: i64) -> Result<bool, ServerFnError> {
    use studio::RetryProductionError;

    match studio()?.retry_production(id.into()).await {
        Ok(()) => Ok(true),
        Err(RetryProductionError::ProductionNotFound | RetryProductionError::NotFailed) => {
            Ok(false)
        }
        Err(RetryProductionError::Studio(error)) => Err(internal(error)),
    }
}

/// The Pipeline Strip (`k3tSzb`) of `production`: each step up to the Final
/// Video, labelled, with its state (`done`, `waiting`, ...). The Publish
/// Kit is not shown.
#[cfg(feature = "ssr")]
pub(crate) fn pipeline_strip(production: &studio::Production) -> Vec<(String, String)> {
    use studio::StepState;

    let coded = production.visual_source.is_coded();
    production
        .steps
        .iter()
        .filter_map(|step| {
            let label = match step.step.slug() {
                "idea" => "Idea",
                "story" => "Story",
                "recording" => "Rekaman",
                "voices" => "Suara",
                "storyboard" => "Storyboard",
                "visuals" if coded => "Coded Scenes",
                "visuals" => "Visual",
                "render" if coded => "Render",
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

/// The budget decision card's answer: `POST /api/production/budget` (Json
/// `{id, choice}`).
#[server(endpoint = "production/budget", input = Json)]
pub async fn decide_budget(id: i64, choice: BudgetChoice) -> Result<BudgetAnswer, ServerFnError> {
    use studio::{BudgetDecision, BudgetDecisionError, Usd};

    let decision = match choice {
        BudgetChoice::Raise { cents } => BudgetDecision::RaiseBudget(Usd::from_cents(cents)),
        BudgetChoice::BackToStoryGate => BudgetDecision::BackToStoryGate,
        BudgetChoice::Cancel => BudgetDecision::Cancel,
    };
    match studio()?.decide_budget(id.into(), decision).await {
        Ok(()) => Ok(BudgetAnswer::Decided),
        Err(BudgetDecisionError::ProductionNotFound | BudgetDecisionError::NotPaused) => {
            Ok(BudgetAnswer::NotPaused)
        }
        Err(BudgetDecisionError::BudgetTooLow { .. }) => Ok(BudgetAnswer::BudgetTooLow),
        Err(BudgetDecisionError::Studio(error)) => Err(internal(error)),
    }
}

/// Between Studio's Production types and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{
        Activity, AspectRatio, BudgetPause, Capability, Cost, Production, ProductionProblem,
        ProductionStats, ProductionStatus, ProductionSummary, Provider, SpendingEntry, Step,
        StepState, Storyboard,
    };

    use super::{
        ActivityView, BudgetPauseView, CodedSceneView, FailureView, OutOfCreditView,
        ProductionFieldError, ProductionRowView, ProductionView, RenderSceneView, RenderView,
        SceneThumbView, StatsView, StepView, ago_label, gate_name, media_url, step_title,
    };
    use crate::niches::duration_label;

    /// A Coded Scene's row: its state as a badge, and why it was fixed or
    /// became a Title Card.
    pub fn coded_scene(scene: studio::CodedSceneReport) -> CodedSceneView {
        use studio::CodedSceneState as State;

        use crate::quality_check::QualityTone as Tone;

        let (badge, tone) = match scene.state {
            State::Waiting => ("Menunggu".to_owned(), Tone::Neutral),
            State::Writing => ("Menulis".to_owned(), Tone::Info),
            State::Checking => ("Memeriksa".to_owned(), Tone::Info),
            State::Fixing => (
                format!("Memperbaiki {}/{}", scene.fixes + 1, super::CODED_MAX_FIXES),
                Tone::Info,
            ),
            State::Ready => ("Siap".to_owned(), Tone::Success),
            State::TitleCard => ("Title Card".to_owned(), Tone::Warning),
        };
        let why = match (&scene.note, scene.reasons.is_empty()) {
            (Some(note), _) => Some(note.clone()),
            (None, false) => Some(
                scene
                    .reasons
                    .iter()
                    .enumerate()
                    .map(|(index, reason)| format!("#{} {reason}", index + 1))
                    .collect::<Vec<_>>()
                    .join(" · "),
            ),
            (None, true) => None,
        };
        CodedSceneView {
            number: scene.number,
            title: format!("Scene {} · {}", scene.number, scene.title),
            badge,
            tone,
            why,
            title_card: scene.state == State::TitleCard,
            calls: format!("{} panggilan Claude", scene.calls),
        }
    }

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

    fn hh_mm_ss(at: time::OffsetDateTime) -> String {
        format!("{:02}:{:02}:{:02}", at.hour(), at.minute(), at.second())
    }

    fn status_code(status: ProductionStatus) -> &'static str {
        match status {
            ProductionStatus::Queued => "queued",
            ProductionStatus::Running => "running",
            ProductionStatus::Waiting => "waiting",
            ProductionStatus::Done => "done",
            ProductionStatus::Failed => "failed",
            ProductionStatus::Rejected => "rejected",
            ProductionStatus::Cancelled => "cancelled",
        }
    }

    pub fn budget_pause(pause: &BudgetPause, autopilot: bool) -> BudgetPauseView {
        BudgetPauseView {
            estimate: pause.estimate.to_string(),
            video_budget: pause.video_budget.to_string(),
            niche_budget: pause.niche_budget.to_string(),
            spent: pause.spent.to_string(),
            motion_clips: format!("{} dari {}", pause.motion_clips, pause.scenes),
            scenes: pause.scenes,
            raise_to: pause.raise_to.to_string(),
            raise_to_cents: pause.raise_to.cents(),
            autopilot,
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
            Capability::Video => "Motion Clip",
            Capability::Music => "Musik",
            Capability::Research => "Riset",
            Capability::SoundEffects => "Sound Effect",
            Capability::Quality => "Quality Check",
            Capability::Alignment => "Penyelarasan take",
            Capability::CodedScene => "Coded Scene",
        };
        let who = match provider {
            Provider::Anthropic => "Claude",
            Provider::ClaudeSubscription => "Claude langganan",
            _ => provider.name(),
        };
        format!("{what} ({who})")
    }

    pub fn view(
        production: Production,
        spending: &[SpendingEntry],
        activity: &[Activity],
    ) -> ProductionView {
        // Subscription calls cost $0; what they would have cost at API
        // prices is shown next to them, as information (ADR-0007).
        let mut totals: Vec<(String, Cost, Option<Cost>)> = Vec::new();
        for entry in spending {
            let label = capability_label(entry.charge.capability, entry.charge.provider);
            let estimate = entry.charge.estimate;
            match totals
                .iter_mut()
                .find(|(existing, _, _)| *existing == label)
            {
                Some((_, total, estimated)) => {
                    *total += entry.charge.cost;
                    if let Some(estimate) = estimate {
                        *estimated = Some(estimated.unwrap_or(Cost::ZERO) + estimate);
                    }
                }
                None => totals.push((label, entry.charge.cost, estimate)),
            }
        }
        let failure = (production.status == ProductionStatus::Failed).then(|| {
            let step = production
                .steps
                .iter()
                .find(|progress| progress.step == production.step);
            FailureView {
                step: production.step.slug().to_owned(),
                step_label: production.step.label().to_owned(),
                error: production
                    .error
                    .clone()
                    .unwrap_or_else(|| "Terjadi kesalahan.".to_owned()),
                at: step.and_then(|progress| progress.finished_at).map(hh_mm_ss),
                retries: step.map_or(0, |progress| progress.retries),
                out_of_credit: production
                    .out_of_credit
                    .as_ref()
                    .map(|credit| OutOfCreditView {
                        provider: credit.provider.name().to_owned(),
                        account: credit.account.clone(),
                        message: credit.message.clone(),
                        scene: credit.scene,
                        scenes: credit.scenes,
                        made: match production.step {
                            Step::Storyboard => "still yang sudah jadi",
                            Step::Visuals => "klip yang sudah jadi",
                            _ => "yang sudah jadi",
                        }
                        .to_owned(),
                    }),
            }
        });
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
            paused: production.paused,
            claude_paused_until: production.claude_paused_until.map(studio::wib_clock),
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
                    retries: step.retries,
                })
                .collect(),
            failure,
            spent: production.spent.to_string(),
            video_budget: production.video_budget.to_string(),
            budget_percent: u32::try_from(budget_percent).unwrap_or(0),
            spending: totals
                .into_iter()
                .map(|(label, cost, estimate)| match estimate {
                    Some(estimate) => (
                        format!("{label} · perkiraan API {estimate}, info"),
                        cost.to_string(),
                    ),
                    None => (label, cost.to_string()),
                })
                .collect(),
            activity: activity
                .iter()
                .map(|entry| ActivityView {
                    time: hh_mm_ss(entry.at),
                    message: entry.message.clone(),
                })
                .collect(),
            voicing: None,
            scenes: Vec::new(),
            budget_pause: None,
            quality_check: None,
            coded_scenes: Vec::new(),
            coded_gate: false,
            render: None,
        }
    }

    /// `5,8` for 5.8: Indonesian decimals.
    fn tenths(value: f64) -> String {
        format!("{value:.1}").replace('.', ",")
    }

    /// The Render step's card, once the step has chosen a resolution.
    pub fn render(status: &studio::RenderStatus) -> Option<RenderView> {
        use studio::RenderSceneState;

        let short_side = status.short_side?;
        let (width, height) = status.size?;
        let limit = studio::SLOW_RENDER_RATIO;
        let resolution = match status.previous_ratio {
            Some(previous) if short_side < 1080 => {
                format!(
                    "{short_side}p (render terakhir {}×, di atas {limit:.0}×)",
                    tenths(previous)
                )
            }
            Some(_) => format!("{short_side}p (di bawah {limit:.0}×)"),
            None => format!("{short_side}p"),
        };
        let total = status.scenes.len();
        let mut done = 0.0_f64;
        let mut current = None;
        let scenes: Vec<RenderSceneView> = status
            .scenes
            .iter()
            .map(|scene| {
                let (label, state) = match scene.state {
                    RenderSceneState::Done { ratio } => {
                        done += 1.0;
                        (format!("{}×", tenths(ratio)), "done")
                    }
                    RenderSceneState::TitleCard => {
                        done += 1.0;
                        ("Title Card".to_owned(), "title-card")
                    }
                    RenderSceneState::Rendering { frame, frames } => {
                        current = Some((scene.number, frame, frames));
                        if frames > 0 {
                            done += f64::from(frame) / f64::from(frames);
                        }
                        let percent = (frame * 100).checked_div(frames).unwrap_or(0);
                        (format!("{percent}%"), "active")
                    }
                    RenderSceneState::Queued => ("antre".to_owned(), "queued"),
                };
                RenderSceneView {
                    number: scene.number,
                    label,
                    state: state.to_owned(),
                }
            })
            .collect();
        let queued = status
            .scenes
            .iter()
            .find(|scene| scene.state == RenderSceneState::Queued)
            .map(|scene| scene.number);
        let active = current.is_some() || status.waiting;
        let now = if let Some((number, frame, frames)) = current {
            if frames > 0 {
                format!("Scene {number} dari {total} · frame {frame} / {frames} · {width}×{height}")
            } else {
                format!("Scene {number} dari {total} · memulai browser")
            }
        } else if status.waiting {
            format!(
                "Menunggu giliran render · Scene {} dari {total}",
                queued.unwrap_or(1)
            )
        } else if let Some(number) = queued {
            format!("Scene {number} dari {total} · {width}×{height}")
        } else {
            format!("{total} Scene dirender · {width}×{height}")
        };
        let meta = match (current, queued) {
            (Some((number, ..)), _) | (None, Some(number)) => {
                format!("Scene {number} dari {total} · {short_side}p")
            }
            (None, None) => format!("{total} Scene · {short_side}p"),
        };
        Some(RenderView {
            active,
            waiting: status.waiting,
            now,
            meta,
            percent: if total == 0 {
                0
            } else {
                (done * 100.0 / total as f64).round() as u32
            },
            scenes,
            ratio: status
                .ratio
                .map(|ratio| format!("{}× durasi", tenths(ratio))),
            resolution,
            estimate: status.estimate.map(|estimate| {
                let minutes = estimate.as_secs_f64() / 60.0;
                if minutes < 1.0 {
                    "kurang dari 1 menit".to_owned()
                } else {
                    format!("±{} menit", minutes.round() as u32)
                }
            }),
        })
    }

    /// The Scene thumbnails: a Scene with a still is done; while the
    /// Storyboard step runs, the first Scene without one is being made.
    pub fn scene_thumbs(
        id: i64,
        view: &ProductionView,
        storyboard: &Storyboard,
    ) -> Vec<SceneThumbView> {
        let making_stills = view
            .steps
            .iter()
            .any(|step| step.slug == "storyboard" && step.state == "running");
        let mut active_taken = false;
        storyboard
            .scenes
            .iter()
            .map(|scene| {
                let state = if scene.regenerating {
                    "active"
                } else if scene.still.is_some() {
                    "done"
                } else if making_stills && !active_taken {
                    active_taken = true;
                    "active"
                } else {
                    "pending"
                };
                SceneThumbView {
                    number: scene.number,
                    still: scene.still.as_deref().map(|key| media_url(id, key)),
                    state: state.to_owned(),
                }
            })
            .collect()
    }

    pub fn stats(stats: &ProductionStats) -> StatsView {
        let mut running_meta = format!("{} Dry Run", stats.running_dry_runs);
        if stats.queued > 0 {
            running_meta.push_str(&format!(" · {} antre", stats.queued));
        }
        let waiting_meta = stats
            .waiting_at
            .iter()
            .filter_map(|(step, count)| Some(format!("{} {count}", gate_name(step.slug())?)))
            .collect::<Vec<_>>()
            .join(" · ");
        let change = i64::from(stats.done_this_month) - i64::from(stats.done_last_month);
        StatsView {
            running: stats.running,
            running_meta,
            waiting: stats.waiting,
            waiting_meta,
            done_this_month: stats.done_this_month,
            done_meta: if change >= 0 {
                format!("+{change} dari bulan lalu")
            } else {
                format!("−{} dari bulan lalu", -change)
            },
            done_up: change > 0,
            spent_this_month: stats.spent_this_month.to_string(),
            limit_reached: false,
        }
    }

    pub fn row(row: ProductionSummary, now: time::OffsetDateTime) -> ProductionRowView {
        let step = row.step.slug();
        let steps = u32::try_from(Step::ALL.len()).unwrap_or(1);
        let progress_label = match row.status {
            ProductionStatus::Queued => "Antre · menunggu giliran".to_owned(),
            ProductionStatus::Running => step_title(step, "running").to_owned(),
            ProductionStatus::Waiting if row.budget_paused => "Menunggu keputusan biaya".to_owned(),
            ProductionStatus::Waiting => match gate_name(step) {
                Some(gate) => format!("Menunggu review {gate}"),
                None => "Menunggu keputusan".to_owned(),
            },
            ProductionStatus::Done => "Final Video siap".to_owned(),
            ProductionStatus::Failed => format!("{} gagal", step_title(step, "pending")),
            ProductionStatus::Rejected => "Ditolak di Review Gate".to_owned(),
            ProductionStatus::Cancelled => "Dibatalkan di keputusan biaya".to_owned(),
        };
        ProductionRowView {
            id: row.id.get(),
            idea: if row.idea.is_empty() {
                "Idea dari riset tren".to_owned()
            } else {
                row.idea
            },
            niche_name: row.niche_name,
            format_label: format!(
                "{} · {}",
                row.format.aspect_ratio,
                duration_label(row.format.duration_seconds)
            ),
            portrait: row.format.aspect_ratio == AspectRatio::Vertical,
            updated: ago_label((now - row.updated_at).whole_seconds()),
            status: status_code(row.status).to_owned(),
            dry_run: row.dry_run,
            step: step.to_owned(),
            progress_label,
            percent: (row.steps_done * 100 / steps).min(100),
            spent: row.spent.to_string(),
            paused: row.paused,
            claude_paused_until: row.claude_paused_until.map(studio::wib_clock),
            thumbnail: row
                .thumbnail
                .as_deref()
                .map(|key| media_url(row.id.get(), key)),
        }
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use studio::Step;

    #[test]
    fn a_step_without_a_title_for_its_state_shows_studios_step_name() {
        for step in Step::ALL {
            assert_eq!(super::step_title(step.slug(), "pending"), step.label());
        }
    }
}
