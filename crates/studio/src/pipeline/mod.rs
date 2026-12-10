//! The Production pipeline: a persisted state machine per Production.
//!
//! A Production sits at one [`Step`] at a time. Each step runs as one
//! `production.advance` job on the queue; when the step finishes, the same
//! transaction marks it done, moves the Production to the next step, and
//! enqueues the next job. A step may instead pause the Production at a
//! Review Gate ([`StepOutcome::Wait`]).
//!
//! Every step is idempotent: before paying for anything it checks whether
//! the result is already recorded (a Story row, a Line's voice, a Scene's
//! still, an asset), and it records each result together with its cost in
//! one transaction. A step that is run again after a crash or a retry
//! therefore skips finished work and never pays for it twice.
//!
//! One module per step; each exposes `run(&StepContext) -> StepOutcome`.

mod assembly;
mod coded;
mod coded_scene;
mod coded_slot;
mod gates;
mod idea;
mod music;
mod places;
mod publish_kit;
mod quality;
mod recording;
mod references;
mod render;
mod story;
mod storyboard;
mod visuals;
mod voices;

use std::borrow::Cow;
use std::path::PathBuf;

use providers::claude::ClaudeBackend;
use providers::language_models::{LanguageModel, LanguageTask};
use providers::{Billed, Capability, Cost, Provider, ProviderError, Providers};
use queue::{Job, NewJob, Queue};
use sqlx::{PgConnection, Postgres, Row, Transaction};
use time::OffsetDateTime;

use crate::telegram::{NotificationEvent, notify};
use crate::{
    AssetKind, CaptionStyle, Error, Format, Niche, ProductionId, ProductionStatus, StepState,
    Studio, Usd,
};

pub(crate) use coded::STYLE_MODULE as CODED_STYLE_MODULE;
pub(crate) use coded_scene::CALLS_PER_SCENE;
pub use gates::Gate;
pub(crate) use gates::pass as pass_gate;
pub(crate) use idea::{STAGE_COMPOSING, STAGE_DONE, STAGE_SCORING, begin_research, total_score};
pub(crate) use music::quote as music_quote;
pub use places::MAX_RUNNING as MAX_RUNNING_PRODUCTIONS;
pub(crate) use places::{admit, queue as queue_production};
pub use publish_kit::AI_LABEL_REMINDER;
pub(crate) use publish_kit::{PUBLISH_KIT_FILE, THUMBNAIL_PREFIX};
pub(crate) use references::{
    REGENERATE_REFERENCE, Reference, characters as cast_references, regenerate_reference_job,
};
pub use render::SLOW_RENDER_RATIO;
pub(crate) use storyboard::{VOICE_TRACK, still_request};
pub(crate) use visuals::{PlannedScene, motion_clip_cost, planned_scenes};

/// The job kind that runs a Production's current step.
pub(crate) const ADVANCE: &str = "production.advance";

/// The job kind that makes one Scene's still again at the Storyboard Gate.
pub(crate) const REGENERATE_STILL: &str = "storyboard.regenerate_still";

/// The job kind that writes every Scene Brief of a Production again at the
/// Storyboard Gate.
pub(crate) const REWRITE_BRIEFS: &str = "storyboard.rewrite_briefs";

/// The job that makes the Operator's change to one Coded Scene (revise,
/// regenerate, make a Title Card) while the Coded Scenes gate waits.
pub(crate) const REVISE_SCENE: &str = "visuals.revise_scene";

/// What a regeneration job at the Storyboard Gate makes again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Regeneration {
    /// A Scene's still (job [`REGENERATE_STILL`], payload `scene`).
    Still,
    /// A new Character's reference (job [`REGENERATE_REFERENCE`], payload
    /// `character`).
    Reference,
    /// Every Scene Brief of a coded Production (job [`REWRITE_BRIEFS`],
    /// payload `production` again).
    Briefs,
}

impl Regeneration {
    fn job_kind(self) -> &'static str {
        match self {
            Regeneration::Still => REGENERATE_STILL,
            Regeneration::Reference => REGENERATE_REFERENCE,
            Regeneration::Briefs => REWRITE_BRIEFS,
        }
    }

    fn payload_key(self) -> &'static str {
        match self {
            Regeneration::Still => "scene",
            Regeneration::Reference => "character",
            Regeneration::Briefs => "production",
        }
    }
}

/// Asset key of the Final Video.
pub(crate) const FINAL_VIDEO: &str = "final.mp4";

/// The pipeline steps, in order, as the Production detail page lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Idea selection, ending at the Idea Gate.
    Idea,
    /// Story writing, ending at the Story Gate.
    Story,
    /// The Recording Gate: the Operator records the Recorded Lines (those
    /// spoken in the Operator's own voice). Passed at once when there are
    /// none.
    Recording,
    /// Voicing every Line and fitting Scene durations to the audio.
    Voices,
    /// Character References and one still per Scene, ending at the
    /// Storyboard Gate.
    Storyboard,
    /// Cost estimate, Downgrade, and the visual of every Scene. For a coded
    /// Niche: each Coded Scene written and previewed at 480p.
    Visuals,
    /// Rendering every Coded Scene at full resolution; a generated Niche
    /// passes at once.
    Render,
    /// Background Music (and later Sound Effects).
    Music,
    /// Assembling the Final Video.
    Assembly,
    /// Writing the Publish Kit.
    PublishKit,
}

impl Step {
    pub const ALL: [Step; 10] = [
        Step::Idea,
        Step::Story,
        Step::Recording,
        Step::Voices,
        Step::Storyboard,
        Step::Visuals,
        Step::Render,
        Step::Music,
        Step::Assembly,
        Step::PublishKit,
    ];

    /// Whether every paid call the step makes is free while Claude runs
    /// on the Operator's subscription (US 10): it calls only Claude, and
    /// YouTube, which costs no money. Such a step is never held by the
    /// Monthly Spending Limit then; a step that adds another paid call must
    /// drop out of this list. For a coded Niche (`coded`) Visuals and
    /// Render join it: Claude writes the Coded Scenes and the rest is
    /// rendered on this machine (spec #75, US 44).
    pub fn free_on_claude_subscription(self, coded: bool) -> bool {
        matches!(self, Step::Idea | Step::Story | Step::PublishKit)
            || (coded && matches!(self, Step::Visuals | Step::Render))
    }

    /// Whether every paid call the step makes is Penulisan, so it is free
    /// while Penulisan runs on LLM Custom (spec #64, US 18). Research
    /// (Idea) stays on Claude, so it is not one of them.
    pub fn only_writes(self) -> bool {
        matches!(self, Step::Story | Step::PublishKit)
    }

    /// Whether the step's job may spend money, so the Monthly Spending
    /// Limit holds it (a Dry Run's never does). Render calls no provider.
    fn spends(self) -> bool {
        self != Step::Render
    }

    /// Stable identifier, used in the database and job payloads.
    pub fn slug(self) -> &'static str {
        match self {
            Step::Idea => "idea",
            Step::Story => "story",
            Step::Recording => "recording",
            Step::Voices => "voices",
            Step::Storyboard => "storyboard",
            Step::Visuals => "visuals",
            Step::Render => "render",
            Step::Music => "music",
            Step::Assembly => "assembly",
            Step::PublishKit => "publish_kit",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.slug() == slug)
    }

    /// The step's name for the Operator, e.g. `Penggabungan`. The one
    /// source of step names: the web's `step_title` falls back to the same
    /// (a test there keeps them equal).
    pub fn label(self) -> &'static str {
        match self {
            Step::Idea => "Idea",
            Step::Story => "Story",
            Step::Recording => "Rekaman",
            Step::Voices => "Suara",
            Step::Storyboard => "Storyboard",
            Step::Visuals => "Visual Scene",
            Step::Render => "Render",
            Step::Music => "Background Music",
            Step::Assembly => "Penggabungan",
            Step::PublishKit => "Publish Kit",
        }
    }

    /// The step after this one; `None` after the last.
    pub fn next(self) -> Option<Step> {
        let index = Self::ALL.iter().position(|step| *step == self)?;
        Self::ALL.get(index + 1).copied()
    }
}

/// How a step ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepOutcome {
    /// Done; move on. `detail` is the note shown on the step.
    Advance { detail: String },
    /// Pause at `gate` until the Operator answers it.
    Wait { gate: Gate, detail: String },
    /// Pause for the Operator's budget decision (US 67): even with every
    /// Scene Downgraded, `estimate` is over the Video Budget. Autopilot
    /// never passes it.
    BudgetPause { estimate: Cost },
    /// Pause for the Operator: Scene number `scene`'s Animated Still failed
    /// its Quality Check (US 75). Autopilot never passes it.
    QualityPause { scene: u32 },
}

/// Why a step did not finish.
#[derive(Debug, thiserror::Error)]
pub(crate) enum StepError {
    #[error("{0}")]
    Provider(#[from] ProviderError),
    #[error("{0}")]
    Compositor(#[from] compositor::CompositorError),
    #[error("{0}")]
    Render(#[from] renderer::RenderError),
    #[error("{0}")]
    Studio(#[from] Error),
    /// The month's spending reached the Monthly Spending Limit before a
    /// paid call: the step stops without failing and waits in the queue.
    #[error("Monthly Spending Limit tercapai")]
    SpendingLimit,
}

impl StepError {
    /// Whether trying the step again later may succeed.
    fn retryable(&self) -> bool {
        match self {
            StepError::Provider(error) => error.retryable,
            StepError::Studio(Error::Database(_)) => true,
            StepError::Studio(Error::Internal(_))
            | StepError::Compositor(_)
            | StepError::Render(_)
            | StepError::SpendingLimit => false,
        }
    }
}

impl Studio {
    /// The stop to record when `error` is a provider's refusal for lack of
    /// credit while the step was making `scene`.
    async fn step_credit_stop(
        &self,
        error: &StepError,
        scene: Option<u32>,
    ) -> Result<Option<crate::out_of_credit::CreditStop>, Error> {
        match error {
            StepError::Provider(error) => self.credit_stop(error, scene).await,
            _ => Ok(None),
        }
    }
}

impl From<sqlx::Error> for StepError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl From<std::io::Error> for StepError {
    fn from(error: std::io::Error) -> Self {
        Self::Studio(Error::Internal(format!("file error: {error}")))
    }
}

/// What a Production is made from: its Niche, Idea, and the Format and
/// Video Budget in force.
#[derive(Debug, Clone)]
pub(crate) struct ProductionRecord {
    pub id: ProductionId,
    pub niche: Niche,
    /// The Idea with its angle, as the writer gets it; empty until one is
    /// chosen at the Idea Gate.
    pub idea: String,
    /// Whether the Production has its Idea (the Operator's own, or one
    /// chosen from research).
    pub has_idea: bool,
    /// The chosen Idea's Trend Evidence, one source per entry.
    pub evidence: Vec<String>,
    pub format: Format,
    pub video_budget: Usd,
    pub dry_run: bool,
    pub status: ProductionStatus,
    pub step: Step,
    /// How many times the finished Production was reopened. A reopened
    /// Production's steps remake only what the Operator changed: its gates
    /// pass on their own and its Story is not fitted again.
    pub reopens: u32,
    /// The Captions style a reopen chose; `None` = the Niche's.
    pub caption_style: Option<CaptionStyle>,
}

/// What a running step can use: the Production, its providers (stand-ins
/// for a Dry Run), the asset store, the ledger, and the activity log.
pub(crate) struct StepContext<'a> {
    pub studio: &'a Studio,
    pub production: ProductionRecord,
    pub step: Step,
    /// Whether this is the job's last attempt: a failure now, even one
    /// worth retrying, is final.
    pub last_attempt: bool,
    /// The Scene (1-based) the step is making, 0 when none; read and
    /// written only through [`StepContext::at_scene`] and
    /// [`StepContext::scene`].
    scene: std::sync::atomic::AtomicU32,
}

/// The providers for one paid call, from [`StepContext::paid`]. Keep it
/// for the length of the call: it holds the provider's concurrency slot.
pub(crate) struct Paid<'a> {
    providers: Cow<'a, Providers>,
    _slot: Option<tokio::sync::OwnedSemaphorePermit>,
}

impl std::ops::Deref for Paid<'_> {
    type Target = Providers;

    fn deref(&self) -> &Providers {
        &self.providers
    }
}

impl Paid<'_> {
    /// Sends this call's `task` to the adapter of `model`: the choice its
    /// slot and spending hold were decided on, never a second reading of
    /// Settings.
    fn on_model(mut self, task: LanguageTask, model: LanguageModel) -> Self {
        match task {
            LanguageTask::Writing => {
                if let Some(writer) = self.providers.writer.on_model(model) {
                    self.providers.to_mut().writer = writer;
                }
            }
            LanguageTask::Quality => {
                if let Some(quality) = self.providers.quality.on_model(model) {
                    self.providers.to_mut().quality = quality;
                }
            }
        }
        self
    }
}

impl Studio {
    /// The providers for one paid call to `provider` for a Production
    /// (`dry_run` or not). For a real Production it first waits for a free
    /// slot under the provider's concurrency limit, then checks the Monthly
    /// Spending Limit: once the month's spending has reached it, the call
    /// is refused with [`StepError::SpendingLimit`], so the limit holds
    /// between the calls of a step as well as between jobs (US 68). Calls
    /// that cost no money are never held: YouTube, Claude on the
    /// Operator's subscription (US 10), and LLM Custom (spec #64, US 18).
    /// Dry Runs are never held either.
    pub(crate) async fn paid(
        &self,
        provider: Provider,
        dry_run: bool,
    ) -> Result<Paid<'_>, StepError> {
        if dry_run {
            return Ok(Paid {
                providers: Cow::Borrowed(&self.dry_run_providers),
                _slot: None,
            });
        }
        let slot = self.provider_slots.take(provider).await;
        let free = match provider {
            Provider::YouTube | Provider::CustomLlm => true,
            Provider::Anthropic => self.claude_backend().await? == ClaudeBackend::Subscription,
            _ => false,
        };
        if !free {
            let mut conn = self.pool.acquire().await?;
            if ledger::limit_reached(&mut conn, self.clock.now()).await? {
                return Err(StepError::SpendingLimit);
            }
        }
        Ok(Paid {
            providers: Cow::Borrowed(&self.providers),
            _slot: slot,
        })
    }

    /// The spending jobs that run while the Monthly Spending Limit holds
    /// the rest: the steps whose calls are all free while Claude runs on
    /// the Operator's subscription ([`Step::free_on_claude_subscription`]),
    /// or, with Penulisan on LLM Custom, the steps that only write
    /// ([`Step::only_writes`]).
    pub(crate) async fn unheld_jobs(&self) -> Result<Option<queue::Unheld>, Error> {
        let (free, coded): (fn(Step) -> bool, bool) = if self.claude_backend().await?
            == ClaudeBackend::Subscription
        {
            (|step| step.free_on_claude_subscription(false), true)
        } else if self.language_model(LanguageTask::Writing).await? == LanguageModel::CustomLlm {
            (Step::only_writes, false)
        } else {
            return Ok(None);
        };
        let mut payloads: Vec<serde_json::Value> = Step::ALL
            .into_iter()
            .filter(|step| free(*step))
            .map(|step| serde_json::json!({ "step": step.slug() }))
            .collect();
        if coded {
            // Visuals and Render of a coded Production are free too, but
            // those of a generated one are not, so they are named by
            // Production.
            let steps: Vec<Step> = Step::ALL
                .into_iter()
                .filter(|step| step.free_on_claude_subscription(true))
                .filter(|step| !step.free_on_claude_subscription(false))
                .collect();
            let ids: Vec<i64> = sqlx::query_scalar(
                "SELECT id FROM productions WHERE visual_source = 'coded' AND step = ANY($1)",
            )
            .bind(
                steps
                    .iter()
                    .map(|step| step.slug().to_owned())
                    .collect::<Vec<_>>(),
            )
            .fetch_all(&self.pool)
            .await?;
            for id in ids {
                payloads.extend(
                    steps
                        .iter()
                        .map(|step| serde_json::json!({ "production": id, "step": step.slug() })),
                );
            }
        }
        Ok(Some(queue::Unheld {
            kinds: vec![ADVANCE.to_owned(), REVISE_SCENE.to_owned()],
            payloads,
        }))
    }
}

impl<'a> StepContext<'a> {
    /// The context of `step` of `production`, making no Scene yet.
    pub fn new(
        studio: &'a Studio,
        production: ProductionRecord,
        step: Step,
        last_attempt: bool,
    ) -> Self {
        Self {
            studio,
            production,
            step,
            last_attempt,
            scene: Default::default(),
        }
    }

    /// The providers for one paid call to `provider`; see
    /// [`Studio::paid`]. When the Monthly Spending Limit refuses it, the
    /// step stops with [`StepError::SpendingLimit`] and waits in the queue.
    pub async fn paid(&self, provider: Provider) -> Result<Paid<'_>, StepError> {
        self.studio.paid(provider, self.production.dry_run).await
    }

    /// The providers for one Penulisan call (Story, Story check and fit,
    /// Publish Kit), on the language model Settings names for it now:
    /// Claude, or LLM Custom, which costs nothing and is never held by the
    /// Monthly Spending Limit (spec #64, US 18). The call goes to the
    /// router's adapter for that model (`providers::language_models`).
    pub async fn paid_writer(&self) -> Result<Paid<'_>, StepError> {
        self.paid_language(LanguageTask::Writing).await
    }

    /// The providers for one Quality Check, on the language model Settings
    /// names for it now, like [`Self::paid_writer`].
    pub async fn paid_quality(&self) -> Result<Paid<'_>, StepError> {
        self.paid_language(LanguageTask::Quality).await
    }

    /// Reads the choice for `task` once: the slot, the spending hold and
    /// the call all follow it.
    async fn paid_language(&self, task: LanguageTask) -> Result<Paid<'_>, StepError> {
        let model = self.studio.language_model(task).await?;
        Ok(self.paid(model.provider()).await?.on_model(task, model))
    }

    /// The providers for one paid image call, on the provider of the
    /// Niche's image model.
    pub async fn paid_images(&self) -> Result<Paid<'_>, StepError> {
        self.paid(self.production.niche.style.image_provider())
            .await
    }

    /// The providers for one paid Motion Clip, on the provider of the
    /// Niche's video model.
    pub async fn paid_video(&self) -> Result<Paid<'_>, StepError> {
        self.paid(self.production.niche.style.video_provider())
            .await
    }

    /// The providers this Production uses. Paid calls go through
    /// [`Self::paid`]; this is for quotes and other free questions.
    pub fn providers(&self) -> &Providers {
        if self.production.dry_run {
            &self.studio.dry_run_providers
        } else {
            &self.studio.providers
        }
    }

    pub fn now(&self) -> OffsetDateTime {
        self.studio.clock.now()
    }

    /// Notes that the step is now making Scene `number`, so a stop for lack
    /// of credit can say where it goes on from (spec #54, US 25).
    pub fn at_scene(&self, number: u32) {
        self.scene
            .store(number, std::sync::atomic::Ordering::Relaxed);
    }

    /// The Scene the step was making last, if any.
    pub fn scene(&self) -> Option<u32> {
        match self.scene.load(std::sync::atomic::Ordering::Relaxed) {
            0 => None,
            number => Some(number),
        }
    }

    pub async fn begin(&self) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
        self.studio.pool.begin().await
    }

    pub fn pool(&self) -> &db::PgPool {
        &self.studio.pool
    }

    /// The path of the asset `key`.
    pub fn asset_path(&self, key: &str) -> PathBuf {
        self.studio.assets.path(self.production.id, key)
    }

    /// Whether the asset `key` is recorded.
    pub async fn has_asset(&self, key: &str) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM production_assets WHERE production_id = $1 AND key = $2)",
        )
        .bind(self.production.id.get())
        .bind(key)
        .fetch_one(&self.studio.pool)
        .await
    }

    /// Writes `bytes` as the asset `key` and records it within `tx`.
    pub async fn store_asset(
        &self,
        tx: &mut PgConnection,
        key: &str,
        kind: AssetKind,
        bytes: &[u8],
    ) -> Result<PathBuf, StepError> {
        let path = self
            .studio
            .assets
            .write(self.production.id, key, bytes)
            .await?;
        self.record_asset(tx, key, kind).await?;
        Ok(path)
    }

    /// Records the asset `key`, a file already at [`Self::asset_path`],
    /// within `tx`.
    pub async fn record_asset(
        &self,
        tx: &mut PgConnection,
        key: &str,
        kind: AssetKind,
    ) -> Result<(), StepError> {
        let bytes = tokio::fs::metadata(self.asset_path(key)).await?.len();
        record_asset(tx, self.production.id, key, kind, bytes, self.now()).await?;
        Ok(())
    }

    /// Records what a provider call cost within `tx`, the transaction that
    /// also records what was bought.
    pub async fn charge<T>(
        &self,
        tx: &mut PgConnection,
        capability: Capability,
        billed: &Billed<T>,
        note: impl Into<String>,
    ) -> Result<(), sqlx::Error> {
        let charge = ledger::Charge {
            production_id: Some(self.production.id.get()),
            niche_id: Some(self.production.niche.id.get()),
            provider: billed.provider,
            capability,
            step: self.step.slug().to_owned(),
            cost: billed.cost,
            estimate: billed.estimate,
            tokens: billed.tokens,
            note: note.into(),
        };
        ledger::record(tx, &charge, self.now()).await
    }

    /// Adds `message` to the Production's activity log.
    pub async fn log(&self, message: impl AsRef<str>) -> Result<(), sqlx::Error> {
        let mut conn = self.studio.pool.acquire().await?;
        log_event(
            &mut conn,
            self.production.id,
            self.step,
            message.as_ref(),
            self.now(),
        )
        .await
    }
}

/// Adds `message` to the activity log of `production`.
pub(crate) async fn log_event(
    conn: &mut PgConnection,
    production: ProductionId,
    step: Step,
    message: &str,
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO production_events (production_id, step, message, at) VALUES ($1, $2, $3, $4)",
    )
    .bind(production.get())
    .bind(step.slug())
    .bind(message)
    .bind(at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Records the asset `key` of `production` (`bytes` long) within `tx`,
/// replacing an earlier record of the same key.
pub(crate) async fn record_asset(
    tx: &mut PgConnection,
    production: ProductionId,
    key: &str,
    kind: AssetKind,
    bytes: u64,
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO production_assets (production_id, key, kind, bytes, created_at) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (production_id, key) \
         DO UPDATE SET kind = EXCLUDED.kind, bytes = EXCLUDED.bytes, \
         created_at = EXCLUDED.created_at",
    )
    .bind(production.get())
    .bind(key)
    .bind(kind.code())
    .bind(i64::try_from(bytes).unwrap_or(i64::MAX))
    .bind(at)
    .execute(tx)
    .await?;
    Ok(())
}

/// The job that runs `step` of `production`. Unless the Production is a
/// Dry Run, it spends money, so the Monthly Spending Limit holds it.
pub(crate) fn advance_job(
    production: ProductionId,
    step: Step,
    dry_run: bool,
    now: OffsetDateTime,
) -> NewJob {
    NewJob::new(
        ADVANCE,
        serde_json::json!({ "production": production.get(), "step": step.slug() }),
        now,
    )
    .spending(!dry_run && step.spends())
}

/// The job that makes the still of `scene` again.
pub(crate) fn regenerate_still_job(
    production: ProductionId,
    scene: i64,
    dry_run: bool,
    now: OffsetDateTime,
) -> NewJob {
    NewJob::new(
        REGENERATE_STILL,
        serde_json::json!({ "production": production.get(), "scene": scene }),
        now,
    )
    .spending(!dry_run)
}

/// The job that makes the pending change to Coded Scene `scene`. The
/// payload names the Visuals step, so a coded Production's job runs on the
/// Claude subscription even while spending is held (like its step).
pub(crate) fn revise_scene_job(
    production: ProductionId,
    scene: i64,
    dry_run: bool,
    now: OffsetDateTime,
) -> NewJob {
    NewJob::new(
        REVISE_SCENE,
        serde_json::json!({
            "production": production.get(),
            "scene": scene,
            "step": Step::Visuals.slug(),
        }),
        now,
    )
    .spending(!dry_run)
}

/// The job that writes every Scene Brief of `production` again.
pub(crate) fn rewrite_briefs_job(
    production: ProductionId,
    dry_run: bool,
    now: OffsetDateTime,
) -> NewJob {
    NewJob::new(
        REWRITE_BRIEFS,
        serde_json::json!({ "production": production.get() }),
        now,
    )
    .spending(!dry_run)
}

/// `m:ss`, e.g. `0:58`.
pub(crate) fn clock_time(ms: i64) -> String {
    let seconds = (ms + 500) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

async fn run_step(step: Step, ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    match step {
        Step::Idea => idea::run(ctx).await,
        Step::Story => story::run(ctx).await,
        Step::Recording => recording::run(ctx).await,
        Step::Voices => voices::run(ctx).await,
        Step::Storyboard => storyboard::run(ctx).await,
        Step::Visuals => visuals::run(ctx).await,
        Step::Render => render::run(ctx).await,
        Step::Music => music::run(ctx).await,
        Step::Assembly => assembly::run(ctx).await,
        Step::PublishKit => publish_kit::run(ctx).await,
    }
}

impl Studio {
    /// Runs the step a `production.advance` job names, then moves the
    /// Production on, pauses it, retries later, or fails it.
    pub(crate) async fn advance(&self, job: &Job) -> Result<(), Error> {
        let production = job.payload["production"].as_i64().map(ProductionId::from);
        let step = job.payload["step"].as_str().and_then(Step::from_slug);
        let (Some(production), Some(step)) = (production, step) else {
            return self
                .fail_job(job, "invalid production.advance payload")
                .await;
        };
        let Some(record) = self.production_record(production).await? else {
            return self.complete_job(job).await;
        };
        if record.status != ProductionStatus::Running || record.step != step {
            // A stale job: the Production moved on, paused, or ended. (A
            // Production gets a job only once it has a place to run; see
            // `places`.)
            return self.complete_job(job).await;
        }

        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        if record.niche.style.visual_source.is_coded()
            && coded_slot::takes_slot(step)
            && !coded_slot::take(&mut tx, production).await?
        {
            return self.wait_for_coded_slot(job, tx, production, step).await;
        }
        set_step_state(&mut tx, production, step, StepState::Running, None, now).await?;
        resume_after_claude_limit(&mut tx, production, step).await?;
        // A turn that was waited for is no longer waited for.
        sqlx::query(
            "UPDATE production_steps SET detail = NULL \
             WHERE production_id = $1 AND step = $2 AND detail = $3",
        )
        .bind(production.get())
        .bind(step.slug())
        .bind(coded_slot::WAITING)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        let dry_run = record.dry_run;
        let ctx = StepContext::new(
            self,
            record,
            step,
            self.retry_policy.retry_at(job, now).is_none(),
        );
        match run_step(step, &ctx).await {
            Ok(outcome) => {
                self.finish_step(job, production, dry_run, step, outcome)
                    .await
            }
            Err(StepError::SpendingLimit) => self.hold_step(job, production, step).await,
            Err(StepError::Provider(ProviderError {
                usage_limit_until: Some(until),
                account,
                ..
            })) => {
                self.pause_for_claude_limit(job, production, step, until, account)
                    .await
            }
            Err(error) => {
                let scene = ctx.scene();
                self.step_failed(job, production, step, error, scene).await
            }
        }
    }

    /// Another coded Production is in Visuals or Render: the step waits for
    /// its turn, and its job comes back in a moment without using an
    /// attempt.
    async fn wait_for_coded_slot(
        &self,
        job: &Job,
        mut tx: Transaction<'static, Postgres>,
        production: ProductionId,
        step: Step,
    ) -> Result<(), Error> {
        let now = self.clock.now();
        let noted: bool = sqlx::query_scalar(
            "SELECT COALESCE(detail = $3, false) FROM production_steps \
             WHERE production_id = $1 AND step = $2",
        )
        .bind(production.get())
        .bind(step.slug())
        .bind(coded_slot::WAITING)
        .fetch_one(&mut *tx)
        .await?;
        if !noted {
            set_step_state(
                &mut tx,
                production,
                step,
                StepState::Pending,
                Some(coded_slot::WAITING),
                now,
            )
            .await?;
            log_event(&mut tx, production, step, coded_slot::WAITING, now).await?;
        }
        let again = now + time::Duration::try_from(coded_slot::RECHECK).unwrap_or_default();
        if Queue::defer(&mut tx, job, again, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    /// Stops `step` where the Claude subscription hit its usage limit
    /// (ADR-0007): the limit is recorded on `account`, the account the call
    /// used (the active one when the adapter did not say). The step is
    /// pending again, the Production shows when it goes on, and its job
    /// waits in the queue until `until` without using an attempt. The
    /// Operator hears of it once per reset time on Telegram. Never falls
    /// back to the API key.
    ///
    /// When the Operator activated another subscription account during the
    /// call, and that one is not at its own limit, the step runs again now
    /// with it instead of waiting.
    async fn pause_for_claude_limit(
        &self,
        job: &Job,
        production: ProductionId,
        step: Step,
        until: OffsetDateTime,
        account: Option<providers::ProviderAccountId>,
    ) -> Result<(), Error> {
        let now = self.clock.now();
        let at = crate::wib_clock(until);
        let mut tx = self.pool.begin().await?;
        let limited = crate::claude_settings::record_limit(&mut tx, until, account).await?;
        let usable = crate::claude_settings::usable_account(&mut tx, now).await?;
        if let (Some(limited), Some(usable)) = (&limited, usable) {
            tracing::info!(
                production = production.get(),
                step = step.slug(),
                "Claude usage limit on an inactive account; running again with the active one"
            );
            set_step_state(&mut tx, production, step, StepState::Pending, None, now).await?;
            let note = format!(
                "{}: kuota langganan Claude akun “{limited}” habis, lanjut dengan akun “{usable}”",
                step.label()
            );
            log_event(&mut tx, production, step, &note, now).await?;
            if Queue::defer(&mut tx, job, now, now).await? {
                tx.commit().await?;
            }
            return Ok(());
        }
        tracing::warn!(production = production.get(), step = step.slug(), %until, "Claude usage limit; paused");
        let detail = format!("Dijeda · kuota Claude, lanjut pukul {at}");
        set_step_state(
            &mut tx,
            production,
            step,
            StepState::Pending,
            Some(&detail),
            now,
        )
        .await?;
        sqlx::query(
            "UPDATE productions SET claude_limit_until = $2, updated_at = $3 WHERE id = $1",
        )
        .bind(production.get())
        .bind(until)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let account = limited.map_or(String::new(), |label| format!(" (akun “{label}”)"));
        let note = format!(
            "{} dijeda: kuota langganan Claude habis{account}, lanjut otomatis pukul {at} WIB",
            step.label()
        );
        log_event(&mut tx, production, step, &note, now).await?;
        notify(
            &mut tx,
            production,
            NotificationEvent::ClaudeLimit(until),
            now,
        )
        .await?;
        if Queue::defer(&mut tx, job, until, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    /// Stops `step` where the Monthly Spending Limit was reached: the step
    /// is pending again and its job goes back to the queue without using an
    /// attempt, held there like any spending job until the month rolls over
    /// or the limit is raised. What the step already made is recorded, so
    /// it picks up from there.
    async fn hold_step(
        &self,
        job: &Job,
        production: ProductionId,
        step: Step,
    ) -> Result<(), Error> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        set_step_state(&mut tx, production, step, StepState::Pending, None, now).await?;
        let note = format!("{} dijeda: Monthly Spending Limit tercapai", step.label());
        log_event(&mut tx, production, step, &note, now).await?;
        if Queue::release(&mut tx, job, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    async fn finish_step(
        &self,
        job: &Job,
        production: ProductionId,
        dry_run: bool,
        step: Step,
        outcome: StepOutcome,
    ) -> Result<(), Error> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        match outcome {
            StepOutcome::Advance { detail } => {
                set_step_state(
                    &mut tx,
                    production,
                    step,
                    StepState::Done,
                    Some(&detail),
                    now,
                )
                .await?;
                match step.next() {
                    Some(next) => {
                        sqlx::query(
                            "UPDATE productions SET step = $2, updated_at = $3 WHERE id = $1",
                        )
                        .bind(production.get())
                        .bind(next.slug())
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;
                        Queue::enqueue(&mut tx, &advance_job(production, next, dry_run, now))
                            .await?;
                    }
                    None => {
                        sqlx::query(
                            "UPDATE productions SET status = 'done', updated_at = $2, \
                             finished_at = $2 WHERE id = $1",
                        )
                        .bind(production.get())
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;
                        log_event(&mut tx, production, step, "Final Video siap", now).await?;
                        notify(&mut tx, production, NotificationEvent::FinalVideo, now).await?;
                        // Its place goes to the next in line.
                        admit(&mut tx, now).await?;
                    }
                }
            }
            StepOutcome::Wait { gate, detail } => {
                set_step_state(
                    &mut tx,
                    production,
                    step,
                    StepState::Waiting,
                    Some(&detail),
                    now,
                )
                .await?;
                sqlx::query(
                    "UPDATE productions SET status = 'waiting', updated_at = $2 WHERE id = $1",
                )
                .bind(production.get())
                .bind(now)
                .execute(&mut *tx)
                .await?;
                let message = format!("Menunggu review di {}", gate.label());
                log_event(&mut tx, production, step, &message, now).await?;
                notify(
                    &mut tx,
                    production,
                    NotificationEvent::GateWaiting(gate),
                    now,
                )
                .await?;
                // A Production waiting for the Operator does not hold a place.
                admit(&mut tx, now).await?;
            }
            StepOutcome::BudgetPause { estimate } => {
                crate::budget_pause::pause(&mut tx, production, step, estimate, now).await?;
            }
            StepOutcome::QualityPause { scene } => {
                crate::quality_check::pause(&mut tx, production, step, scene, now).await?;
            }
        }
        if Queue::complete(&mut tx, job, now).await? {
            tx.commit().await?;
        } else {
            tracing::warn!(
                job = job.id.get(),
                "job was reclaimed; its result is dropped"
            );
        }
        Ok(())
    }

    async fn step_failed(
        &self,
        job: &Job,
        production: ProductionId,
        step: Step,
        error: StepError,
        scene: Option<u32>,
    ) -> Result<(), Error> {
        let now = self.clock.now();
        let out_of_credit = self.step_credit_stop(&error, scene).await?;
        let message = match &out_of_credit {
            Some(stop) => stop.reason(),
            None => error.to_string(),
        };
        if let Some(run_at) = self.retry_at(job, &error, now) {
            tracing::warn!(production = production.get(), step = step.slug(), %message, "step failed; retrying");
            let mut tx = self.pool.begin().await?;
            sqlx::query(
                "UPDATE production_steps SET retries = retries + 1 \
                 WHERE production_id = $1 AND step = $2",
            )
            .bind(production.get())
            .bind(step.slug())
            .execute(&mut *tx)
            .await?;
            let note = format!("{} gagal, dicoba lagi otomatis: {message}", step.label());
            log_event(&mut tx, production, step, &note, now).await?;
            if Queue::retry(&mut tx, job, &message, run_at, now).await? {
                tx.commit().await?;
            }
            return Ok(());
        }
        tracing::error!(production = production.get(), step = step.slug(), %message, "step failed");
        let mut tx = self.pool.begin().await?;
        set_step_state(
            &mut tx,
            production,
            step,
            StepState::Failed,
            Some(&message),
            now,
        )
        .await?;
        sqlx::query(
            "UPDATE productions SET status = 'failed', error = $2, updated_at = $3 WHERE id = $1",
        )
        .bind(production.get())
        .bind(&message)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        crate::out_of_credit::record(&mut tx, production, out_of_credit.as_ref()).await?;
        let note = match out_of_credit {
            Some(_) => message.clone(),
            None => format!("Gagal: {message}"),
        };
        log_event(&mut tx, production, step, &note, now).await?;
        notify(&mut tx, production, NotificationEvent::Failed, now).await?;
        admit(&mut tx, now).await?;
        if Queue::fail(&mut tx, job, &message, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    /// Runs a job that makes something at the Storyboard Gate again (a
    /// Scene's still or a new Character's reference). A failure worth
    /// retrying retries the job; one that will not go away keeps the old
    /// file and records why. The Production keeps waiting at the Storyboard
    /// Gate either way.
    pub(crate) async fn regenerate_now(&self, job: &Job, what: Regeneration) -> Result<(), Error> {
        let production = job.payload["production"].as_i64().map(ProductionId::from);
        let item = job.payload[what.payload_key()].as_i64();
        let (Some(production), Some(item)) = (production, item) else {
            return self
                .fail_job(job, &format!("invalid {} payload", what.job_kind()))
                .await;
        };
        let Some(record) = self.production_record(production).await? else {
            return self.complete_job(job).await;
        };
        let ctx = StepContext::new(
            self,
            record,
            Step::Storyboard,
            self.retry_policy.retry_at(job, self.clock.now()).is_none(),
        );
        let result = match what {
            Regeneration::Still => storyboard::regenerate(&ctx, item).await,
            Regeneration::Reference => references::regenerate(&ctx, item).await,
            Regeneration::Briefs => coded::rewrite_briefs(&ctx).await,
        };
        let error = match result {
            Ok(()) => return self.complete_job(job).await,
            Err(StepError::SpendingLimit) => {
                // Held in the queue until spending may go on.
                let mut conn = self.pool.acquire().await?;
                Queue::release(&mut conn, job, self.clock.now()).await?;
                return Ok(());
            }
            Err(error) => error,
        };
        let now = self.clock.now();
        let out_of_credit = self.step_credit_stop(&error, None).await?;
        let message = match &out_of_credit {
            Some(stop) => stop.reason(),
            None => error.to_string(),
        };
        let kind = what.job_kind();
        if let Some(run_at) = self.retry_at(job, &error, now) {
            tracing::warn!(production = production.get(), item, kind, %message, "regeneration failed; retrying");
            let mut conn = self.pool.acquire().await?;
            Queue::retry(&mut conn, job, &message, run_at, now).await?;
            return Ok(());
        }
        tracing::error!(production = production.get(), item, kind, %message, "regeneration failed");
        let mut tx = self.pool.begin().await?;
        let note = match what {
            Regeneration::Still => storyboard::give_up(&mut tx, production, item, &message).await?,
            Regeneration::Reference => {
                references::give_up(&mut tx, production, item, &message).await?
            }
            Regeneration::Briefs => coded::give_up_rewrite(&mut tx, production, &message).await?,
        };
        log_event(&mut tx, production, Step::Storyboard, &note, now).await?;
        if out_of_credit.is_some() {
            // The Production stays at the gate; the Operator hears of it
            // once and can regenerate again after switching account.
            notify(
                &mut tx,
                production,
                NotificationEvent::RegenerationOutOfCredit(note),
                now,
            )
            .await?;
        }
        if Queue::fail(&mut tx, job, &message, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    /// Runs the job of an Operator's change to a Coded Scene: the Scene is
    /// revised, written again or made a Title Card, and its 480p preview is
    /// made again. The Production keeps waiting at the Coded Scenes gate. A
    /// usage limit waits for the reset; a failure worth retrying retries;
    /// one that will not go away puts the Scene back as it was and says why
    /// in its history.
    pub(crate) async fn revise_scene_now(&self, job: &Job) -> Result<(), Error> {
        let production = job.payload["production"].as_i64().map(ProductionId::from);
        let scene = job.payload["scene"].as_i64();
        let (Some(production), Some(scene)) = (production, scene) else {
            return self
                .fail_job(job, "invalid visuals.revise_scene payload")
                .await;
        };
        let Some(record) = self.production_record(production).await? else {
            return self.complete_job(job).await;
        };
        let ctx = StepContext::new(
            self,
            record,
            Step::Visuals,
            self.retry_policy.retry_at(job, self.clock.now()).is_none(),
        );
        let error = match Box::pin(coded::revise(&ctx, scene)).await {
            Ok(()) => return self.complete_job(job).await,
            Err(StepError::SpendingLimit) => {
                let mut conn = self.pool.acquire().await?;
                Queue::release(&mut conn, job, self.clock.now()).await?;
                return Ok(());
            }
            Err(error) => error,
        };
        let now = self.clock.now();
        if let StepError::Provider(ProviderError {
            usage_limit_until: Some(until),
            account,
            ..
        }) = &error
        {
            let mut tx = self.pool.begin().await?;
            crate::claude_settings::record_limit(&mut tx, *until, *account).await?;
            let note = format!(
                "Revisi Scene dijeda: kuota langganan Claude habis, lanjut otomatis pukul {} WIB",
                crate::wib_clock(*until)
            );
            log_event(&mut tx, production, Step::Visuals, &note, now).await?;
            if Queue::defer(&mut tx, job, *until, now).await? {
                tx.commit().await?;
            }
            return Ok(());
        }
        let out_of_credit = self.step_credit_stop(&error, None).await?;
        let message = match &out_of_credit {
            Some(stop) => stop.reason(),
            None => error.to_string(),
        };
        if let Some(run_at) = self.retry_at(job, &error, now) {
            tracing::warn!(production = production.get(), scene, %message, "Coded Scene change failed; retrying");
            let mut conn = self.pool.acquire().await?;
            Queue::retry(&mut conn, job, &message, run_at, now).await?;
            return Ok(());
        }
        tracing::error!(production = production.get(), scene, %message, "Coded Scene change failed");
        if let Err(error) = coded::give_up_revision(&ctx, scene, &message).await {
            tracing::error!(production = production.get(), scene, %error, "could not put the Scene back");
        }
        let mut tx = self.pool.begin().await?;
        if out_of_credit.is_some() {
            notify(
                &mut tx,
                production,
                NotificationEvent::RegenerationOutOfCredit(message.clone()),
                now,
            )
            .await?;
        }
        if Queue::fail(&mut tx, job, &message, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    /// When `job` should run again after failing with `error`: `None` when
    /// the error is fatal or the job has used up its attempts. A provider
    /// that named a longer wait (Runware's `Retry-After`) gets it.
    pub(crate) fn retry_at(
        &self,
        job: &Job,
        error: &StepError,
        now: OffsetDateTime,
    ) -> Option<OffsetDateTime> {
        if !error.retryable() {
            return None;
        }
        let backoff = self.retry_policy.retry_at(job, now)?;
        let asked = match error {
            StepError::Provider(ProviderError {
                retry_after: Some(wait),
                ..
            }) => time::Duration::try_from(*wait).ok().map(|wait| now + wait),
            _ => None,
        };
        Some(asked.map_or(backoff, |asked| asked.max(backoff)))
    }

    pub(crate) async fn complete_job(&self, job: &Job) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        if Queue::complete(&mut tx, job, self.clock.now()).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    pub(crate) async fn fail_job(&self, job: &Job, error: &str) -> Result<(), Error> {
        tracing::error!(job = job.id.get(), kind = %job.kind, %error, "job failed");
        let mut tx = self.pool.begin().await?;
        if Queue::fail(&mut tx, job, error, self.clock.now()).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    pub(crate) async fn production_record(
        &self,
        id: ProductionId,
    ) -> Result<Option<ProductionRecord>, Error> {
        let row = sqlx::query(
            "SELECT p.niche_id, i.text AS idea, i.angle, i.evidence, p.dry_run, p.aspect_ratio, \
             p.duration_seconds, p.video_budget_cents, p.status, p.step, p.reopens, \
             p.caption_style, p.narrator_voice_id, p.narrator_voice_name, p.visual_source, \
             p.coded_look FROM productions p LEFT JOIN ideas i ON i.id = p.idea_id \
             WHERE p.id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let niche_id: i64 = row.try_get("niche_id")?;
        let Some(mut niche) = self.niche(niche_id.into()).await? else {
            return Ok(None);
        };
        // A Production's own Narrator voice stands in for the Niche's in
        // every step (US 22).
        if let Some(voice) = crate::productions::narrator_voice(&row)? {
            niche.style.narrator_voice = Some(voice);
        }
        // So is what the Production started with as its visual source: a
        // Niche switched to coded or back changes only later Productions.
        let visual_source: String = row.try_get("visual_source")?;
        niche.style.visual_source = crate::VisualSource::from_slug(&visual_source)
            .ok_or_else(|| Error::Internal(format!("unknown visual source {visual_source:?}")))?;
        niche.style.coded_look = row
            .try_get::<Option<sqlx::types::Json<renderer::look::CodedLook>>, _>("coded_look")?
            .map_or_else(crate::default_coded_look, |look| look.0);
        let aspect_ratio: String = row.try_get("aspect_ratio")?;
        let duration_seconds: i32 = row.try_get("duration_seconds")?;
        let status: String = row.try_get("status")?;
        let step: String = row.try_get("step")?;
        let idea: Option<String> = row.try_get("idea")?;
        let angle: Option<String> = row.try_get("angle")?;
        let evidence: Option<serde_json::Value> = row.try_get("evidence")?;
        Ok(Some(ProductionRecord {
            id,
            niche,
            has_idea: idea.is_some(),
            idea: match (idea, angle) {
                (Some(idea), Some(angle)) if !angle.trim().is_empty() => {
                    format!("{idea} — {angle}")
                }
                (idea, _) => idea.unwrap_or_default(),
            },
            evidence: evidence
                .as_ref()
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    let text = item.get("text")?.as_str()?;
                    Some(match item.get("url").and_then(serde_json::Value::as_str) {
                        Some(url) => format!("{text} ({url})"),
                        None => text.to_owned(),
                    })
                })
                .collect(),
            format: Format {
                aspect_ratio: aspect_ratio
                    .parse()
                    .map_err(|_| Error::Internal(format!("bad aspect ratio {aspect_ratio:?}")))?,
                duration_seconds: u32::try_from(duration_seconds).unwrap_or_default(),
            },
            video_budget: Usd::from_cents(row.try_get("video_budget_cents")?),
            dry_run: row.try_get("dry_run")?,
            status: ProductionStatus::from_code(&status)
                .ok_or_else(|| Error::Internal(format!("unknown status {status:?}")))?,
            step: Step::from_slug(&step)
                .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?,
            reopens: u32::try_from(row.try_get::<i32, _>("reopens")?).unwrap_or_default(),
            caption_style: row
                .try_get::<Option<String>, _>("caption_style")?
                .as_deref()
                .and_then(CaptionStyle::from_slug),
        }))
    }
}

/// Resumes every Production waiting on the Claude subscription's usage
/// limit now, because the Operator activated account `label` (spec #54,
/// US 8): the pause is cleared as when its step runs again
/// ([`resume_after_claude_limit`]), and its deferred job is due at once.
/// Returns how many Productions were waiting.
pub(crate) async fn resume_claude_waits(
    pool: &sqlx::PgPool,
    label: &str,
    now: OffsetDateTime,
) -> Result<usize, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let waiting: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, step FROM productions \
         WHERE status = 'running' AND claude_limit_until IS NOT NULL ORDER BY id FOR UPDATE",
    )
    .fetch_all(&mut *tx)
    .await?;
    let note = format!("Lanjut sekarang: akun Claude “{label}” diaktifkan");
    for (id, step) in &waiting {
        let production = ProductionId::from(*id);
        let Some(step) = Step::from_slug(step) else {
            continue;
        };
        resume_after_claude_limit(&mut tx, production, step).await?;
        log_event(&mut tx, production, step, &note, now).await?;
        Queue::run_now(
            &mut tx,
            ADVANCE,
            &serde_json::json!({ "production": id }),
            now,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(waiting.len())
}

/// Clears the usage-limit pause of `production`, whose `step` runs again,
/// and the pause's note on the step.
async fn resume_after_claude_limit(
    conn: &mut PgConnection,
    production: ProductionId,
    step: Step,
) -> Result<(), sqlx::Error> {
    let resumed = sqlx::query(
        "UPDATE productions SET claude_limit_until = NULL \
         WHERE id = $1 AND claude_limit_until IS NOT NULL",
    )
    .bind(production.get())
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if resumed > 0 {
        sqlx::query(
            "UPDATE production_steps SET detail = NULL WHERE production_id = $1 AND step = $2",
        )
        .bind(production.get())
        .bind(step.slug())
        .execute(conn)
        .await?;
    }
    Ok(())
}

pub(crate) async fn set_step_state(
    tx: &mut PgConnection,
    production: ProductionId,
    step: Step,
    state: StepState,
    detail: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    let finished = matches!(state, StepState::Done | StepState::Failed);
    sqlx::query(
        "UPDATE production_steps SET state = $3, detail = COALESCE($4, detail), \
         started_at = COALESCE(started_at, $5), \
         finished_at = CASE WHEN $6 THEN $5 ELSE NULL END \
         WHERE production_id = $1 AND step = $2",
    )
    .bind(production.get())
    .bind(step.slug())
    .bind(state.code())
    .bind(detail)
    .bind(now)
    .bind(finished)
    .execute(tx)
    .await?;
    Ok(())
}
