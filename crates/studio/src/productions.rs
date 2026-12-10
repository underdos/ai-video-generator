//! Productions: starting one from the Operator's own Idea or from trend
//! research (US 22, 23, 28, 32, 98) and reading its progress. The pipeline
//! that moves it forward is `crate::pipeline`.

use std::path::PathBuf;

use ledger::Ledger;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use crate::niches::{MAX_DURATION_SECONDS, MIN_DURATION_SECONDS};
use crate::pipeline::{self, Step};
use crate::{
    AspectRatio, BudgetPause, Cost, Error, Format, NarratorVoice, NicheId, SpendingEntry, Studio,
    Usd,
};

/// Identifies a Production.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProductionId(i64);

impl ProductionId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for ProductionId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// The Operator's request to start a Production from their own Idea.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartProduction {
    pub niche: NicheId,
    /// The Idea, in the Operator's words.
    pub idea: String,
    /// Overrides the Niche's default Format for this Production only.
    pub format: Option<Format>,
    /// Overrides the Niche's Video Budget for this Production only.
    pub video_budget: Option<Usd>,
    /// Overrides the Niche's Narrator voice for this Production only.
    pub narrator_voice: Option<NarratorVoice>,
    /// Use stand-in providers and spend nothing.
    pub dry_run: bool,
}

/// The Operator's request to start a Production whose Idea comes from trend
/// research: it researches first and waits at the Idea Gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartResearch {
    pub niche: NicheId,
    /// Overrides the Niche's default Format for this Production only.
    pub format: Option<Format>,
    /// Overrides the Niche's Video Budget for this Production only.
    pub video_budget: Option<Usd>,
    /// Overrides the Niche's Narrator voice for this Production only.
    pub narrator_voice: Option<NarratorVoice>,
    /// Use stand-in providers and spend nothing.
    pub dry_run: bool,
}

/// Something wrong with a [`StartProduction`] or [`StartResearch`] request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProductionProblem {
    IdeaMissing,
    DurationOutOfRange { min_seconds: u32, max_seconds: u32 },
    VideoBudgetNotPositive,
}

#[derive(Debug, thiserror::Error)]
pub enum StartProductionError {
    #[error("the Niche does not exist")]
    NicheNotFound,
    #[error("the Production request is invalid: {0:?}")]
    Invalid(Vec<ProductionProblem>),
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for StartProductionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// Where a Production stands as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionStatus {
    /// Waiting in line for a place to run (at most two run at once).
    Queued,
    Running,
    /// Paused at a Review Gate or for a decision.
    Waiting,
    Done,
    Failed,
    /// The Operator rejected it at a Review Gate; it ended there.
    Rejected,
    /// The Operator cancelled it at a budget decision; it ended there.
    Cancelled,
}

impl ProductionStatus {
    pub(crate) fn code(self) -> &'static str {
        match self {
            ProductionStatus::Queued => "queued",
            ProductionStatus::Running => "running",
            ProductionStatus::Waiting => "waiting",
            ProductionStatus::Done => "done",
            ProductionStatus::Failed => "failed",
            ProductionStatus::Rejected => "rejected",
            ProductionStatus::Cancelled => "cancelled",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        [
            ProductionStatus::Queued,
            ProductionStatus::Running,
            ProductionStatus::Waiting,
            ProductionStatus::Done,
            ProductionStatus::Failed,
            ProductionStatus::Rejected,
            ProductionStatus::Cancelled,
        ]
        .into_iter()
        .find(|status| status.code() == code)
    }
}

/// Where one pipeline step stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Pending,
    Running,
    /// Waiting at its Review Gate.
    Waiting,
    Done,
    Failed,
}

impl StepState {
    pub(crate) fn code(self) -> &'static str {
        match self {
            StepState::Pending => "pending",
            StepState::Running => "running",
            StepState::Waiting => "waiting",
            StepState::Done => "done",
            StepState::Failed => "failed",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        [
            StepState::Pending,
            StepState::Running,
            StepState::Waiting,
            StepState::Done,
            StepState::Failed,
        ]
        .into_iter()
        .find(|state| state.code() == code)
    }
}

/// One pipeline step of a Production.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepProgress {
    pub step: Step,
    pub state: StepState,
    /// A short note, e.g. `14 Line · 0:58`, or the error of a failed step.
    pub detail: Option<String>,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    /// Automatic retries after failures worth retrying (a timeout, a rate
    /// limit), since the step last started afresh.
    pub retries: u32,
}

/// A Production as the Operator sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Production {
    pub id: ProductionId,
    pub niche: NicheId,
    pub niche_name: String,
    /// The Idea; empty while trend research has not had one chosen.
    pub idea: String,
    pub format: Format,
    pub video_budget: Usd,
    /// The Narrator voice chosen for this Production only; `None` uses the
    /// Niche's.
    pub narrator_voice: Option<NarratorVoice>,
    pub dry_run: bool,
    /// How its visuals are made: the Niche's source when it started.
    pub visual_source: crate::VisualSource,
    pub status: ProductionStatus,
    /// The step the Production is at (the last one once done).
    pub step: Step,
    /// Every pipeline step, in order.
    pub steps: Vec<StepProgress>,
    /// Why the Production failed.
    pub error: Option<String>,
    /// Set while it is failed because a provider's account ran out of
    /// credit ("Kredit habis", spec #54 US 23).
    pub out_of_credit: Option<crate::OutOfCredit>,
    /// What it has spent so far, from the ledger.
    pub spent: Cost,
    /// Whether the Monthly Spending Limit holds it: it would run, but the
    /// month's spending has reached the limit.
    pub paused: bool,
    /// The budget decision it waits for, if it paused for one (US 67).
    pub budget_pause: Option<BudgetPause>,
    /// When it goes on by itself, while its step waits for the Claude
    /// subscription's usage limit to reset (ADR-0007).
    pub claude_paused_until: Option<OffsetDateTime>,
    /// The Final Video file, once assembled.
    pub final_video: Option<PathBuf>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// One entry of a Production's activity log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub at: OffsetDateTime,
    pub step: Step,
    pub message: String,
}

/// A Production about to be inserted by [`insert_production`].
pub(crate) struct NewProduction {
    pub niche: NicheId,
    /// The `ideas` row it makes; `None` researches one first.
    pub idea: Option<i64>,
    pub format: Format,
    pub video_budget: Usd,
    /// Overrides the Niche's Narrator voice.
    pub narrator_voice: Option<NarratorVoice>,
    pub dry_run: bool,
}

/// Inserts `new` with its steps and logs `message`, in the caller's
/// transaction. It runs now if a place is free, else waits in line.
pub(crate) async fn insert_production(
    tx: &mut PgConnection,
    new: NewProduction,
    message: &str,
    now: OffsetDateTime,
) -> Result<ProductionId, Error> {
    let first = Step::ALL[0];
    let narrator_voice = crate::niche_style::qualified_narrator(new.narrator_voice.clone());
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO productions (niche_id, idea_id, dry_run, aspect_ratio, \
         duration_seconds, video_budget_cents, status, step, created_at, updated_at, \
         narrator_voice_id, narrator_voice_name, visual_source, coded_look) \
         SELECT $1, $2, $3, $4, $5, $6, 'queued', $7, $8, $8, $9, $10, \
                n.visual_source, n.coded_look FROM niches n WHERE n.id = $1 RETURNING id",
    )
    .bind(new.niche.get())
    .bind(new.idea)
    .bind(new.dry_run)
    .bind(new.format.aspect_ratio.to_string())
    .bind(i32::try_from(new.format.duration_seconds).unwrap_or(i32::MAX))
    .bind(new.video_budget.cents())
    .bind(first.slug())
    .bind(now)
    .bind(narrator_voice.as_ref().map(|voice| voice.id.as_str()))
    .bind(narrator_voice.as_ref().map(|voice| voice.name.as_str()))
    .fetch_one(&mut *tx)
    .await?;
    for step in Step::ALL {
        sqlx::query(
            "INSERT INTO production_steps (production_id, step, state) \
             VALUES ($1, $2, 'pending')",
        )
        .bind(id)
        .bind(step.slug())
        .execute(&mut *tx)
        .await?;
    }
    if new.idea.is_none() {
        pipeline::begin_research(&mut *tx, ProductionId(id), None, now).await?;
        sqlx::query(
            "UPDATE production_steps SET detail = 'Riset tren · antre' \
             WHERE production_id = $1 AND step = $2",
        )
        .bind(id)
        .bind(first.slug())
        .execute(&mut *tx)
        .await?;
    }
    pipeline::log_event(&mut *tx, ProductionId(id), first, message, now).await?;
    // It runs now if a place is free, else waits in line.
    pipeline::admit(&mut *tx, now).await?;
    tracing::info!(
        production = id,
        dry_run = new.dry_run,
        research = new.idea.is_none(),
        "Production started"
    );
    Ok(ProductionId(id))
}

/// The per-Production overrides of a Niche's defaults (US 22).
struct Overrides {
    format: Option<Format>,
    video_budget: Option<Usd>,
    narrator_voice: Option<NarratorVoice>,
}

/// The Narrator voice override stored on a Production row (columns
/// `narrator_voice_id`, `narrator_voice_name`).
pub(crate) fn narrator_voice(row: &sqlx::postgres::PgRow) -> Result<Option<NarratorVoice>, Error> {
    let id: Option<String> = row.try_get("narrator_voice_id")?;
    let name: Option<String> = row.try_get("narrator_voice_name")?;
    Ok(id.map(|id| NarratorVoice {
        id,
        name: name.unwrap_or_default(),
    }))
}

/// The Format stored on a Production row.
pub(crate) fn parse_format(aspect_ratio: &str, duration_seconds: i32) -> Result<Format, Error> {
    Ok(Format {
        aspect_ratio: aspect_ratio
            .parse::<AspectRatio>()
            .map_err(|_| Error::Internal(format!("bad aspect ratio {aspect_ratio:?}")))?,
        duration_seconds: u32::try_from(duration_seconds)
            .map_err(|_| Error::Internal(format!("bad duration {duration_seconds}")))?,
    })
}

impl Studio {
    /// Starts a Production of the Operator's own Idea in the Niche
    /// `request.niche`. It runs in the background; follow it with
    /// [`Studio::production`].
    pub async fn start_production(
        &self,
        request: StartProduction,
    ) -> Result<ProductionId, StartProductionError> {
        let idea = request.idea.trim().to_owned();
        let mut problems = Vec::new();
        if idea.is_empty() {
            problems.push(ProductionProblem::IdeaMissing);
        }
        self.start(
            request.niche,
            Some(idea),
            Overrides {
                format: request.format,
                video_budget: request.video_budget,
                narrator_voice: request.narrator_voice,
            },
            request.dry_run,
            problems,
        )
        .await
    }

    /// Starts a Production in the Niche `request.niche` that researches
    /// trends first and waits at the Idea Gate with the Ideas it found
    /// (see [`Studio::idea_gate`]).
    pub async fn start_research(
        &self,
        request: StartResearch,
    ) -> Result<ProductionId, StartProductionError> {
        self.start(
            request.niche,
            None,
            Overrides {
                format: request.format,
                video_budget: request.video_budget,
                narrator_voice: request.narrator_voice,
            },
            request.dry_run,
            Vec::new(),
        )
        .await
    }

    /// Starts a Production of `idea`, or one that researches its Idea when
    /// there is none, after checking the request.
    async fn start(
        &self,
        niche: NicheId,
        idea: Option<String>,
        overrides: Overrides,
        dry_run: bool,
        mut problems: Vec<ProductionProblem>,
    ) -> Result<ProductionId, StartProductionError> {
        let Overrides {
            format,
            video_budget,
            narrator_voice,
        } = overrides;
        // A voice without an id is no override.
        let narrator_voice = narrator_voice.filter(|voice| !voice.id.trim().is_empty());
        if let Some(format) = format
            && !(MIN_DURATION_SECONDS..=MAX_DURATION_SECONDS).contains(&format.duration_seconds)
        {
            problems.push(ProductionProblem::DurationOutOfRange {
                min_seconds: MIN_DURATION_SECONDS,
                max_seconds: MAX_DURATION_SECONDS,
            });
        }
        if video_budget.is_some_and(|budget| budget.cents() <= 0) {
            problems.push(ProductionProblem::VideoBudgetNotPositive);
        }
        if !problems.is_empty() {
            return Err(StartProductionError::Invalid(problems));
        }
        let niche = self
            .niche(niche)
            .await?
            .ok_or(StartProductionError::NicheNotFound)?;
        let format = format.unwrap_or(niche.settings.format);
        let video_budget = video_budget.unwrap_or(niche.settings.video_budget);
        let now = self.clock.now();

        let mut tx = self.pool.begin().await?;
        let idea_id: Option<i64> = match &idea {
            Some(idea) => Some(
                sqlx::query_scalar(
                    "INSERT INTO ideas (niche_id, text, origin, created_at) \
                     VALUES ($1, $2, 'manual', $3) RETURNING id",
                )
                .bind(niche.id.get())
                .bind(idea)
                .bind(now)
                .fetch_one(&mut *tx)
                .await?,
            ),
            None => None,
        };
        let message = match (idea.is_none(), dry_run) {
            (false, false) => "Produksi dimulai",
            (false, true) => "Produksi dimulai · Dry Run",
            (true, false) => "Produksi dimulai · riset tren",
            (true, true) => "Produksi dimulai · riset tren · Dry Run",
        };
        let new = NewProduction {
            niche: niche.id,
            idea: idea_id,
            format,
            video_budget,
            narrator_voice,
            dry_run,
        };
        let id = insert_production(&mut tx, new, message, now).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// The Production `id`, if it exists.
    pub async fn production(&self, id: ProductionId) -> Result<Option<Production>, Error> {
        let row = sqlx::query(&format!(
            "SELECT p.id, p.niche_id, n.name AS niche_name, COALESCE(i.text, '') AS idea, \
             p.dry_run, p.aspect_ratio, p.duration_seconds, p.video_budget_cents, p.status, \
             p.step, p.error, p.created_at, p.updated_at, p.narrator_voice_id, \
             p.narrator_voice_name, p.claude_limit_until, p.visual_source, {} \
             FROM productions p JOIN niches n ON n.id = p.niche_id \
             LEFT JOIN ideas i ON i.id = p.idea_id WHERE p.id = $1",
            crate::out_of_credit::COLUMNS
        ))
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };

        let mut steps = Vec::with_capacity(Step::ALL.len());
        for step_row in sqlx::query(
            "SELECT step, state, detail, started_at, finished_at, retries FROM production_steps \
             WHERE production_id = $1",
        )
        .bind(id.0)
        .fetch_all(&self.pool)
        .await?
        {
            let step: String = step_row.try_get("step")?;
            let state: String = step_row.try_get("state")?;
            steps.push(StepProgress {
                step: Step::from_slug(&step)
                    .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?,
                state: StepState::from_code(&state)
                    .ok_or_else(|| Error::Internal(format!("unknown step state {state:?}")))?,
                detail: step_row.try_get("detail")?,
                started_at: step_row.try_get("started_at")?,
                finished_at: step_row.try_get("finished_at")?,
                retries: u32::try_from(step_row.try_get::<i32, _>("retries")?).unwrap_or(0),
            });
        }
        steps.sort_by_key(|progress| Step::ALL.iter().position(|step| *step == progress.step));

        let final_video: Option<String> = sqlx::query_scalar(
            "SELECT key FROM production_assets WHERE production_id = $1 AND key = $2",
        )
        .bind(id.0)
        .bind(pipeline::FINAL_VIDEO)
        .fetch_optional(&self.pool)
        .await?;

        let aspect_ratio: String = row.try_get("aspect_ratio")?;
        let duration_seconds: i32 = row.try_get("duration_seconds")?;
        let status: String = row.try_get("status")?;
        let status = ProductionStatus::from_code(&status)
            .ok_or_else(|| Error::Internal(format!("unknown status {status:?}")))?;
        let step: String = row.try_get("step")?;
        let step = Step::from_slug(&step)
            .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?;
        let dry_run: bool = row.try_get("dry_run")?;
        let step_state = steps
            .iter()
            .find(|progress| progress.step == step)
            .map_or(StepState::Pending, |progress| progress.state);
        let paused = crate::spending::paused_by_limit(
            self.spending_halted().await?,
            dry_run,
            status,
            step_state,
        );
        let video_budget = Usd::from_cents(row.try_get("video_budget_cents")?);
        let spent = Ledger::new(self.pool.clone())
            .production_total(id.0)
            .await?;
        let mut conn = self.pool.acquire().await?;
        let budget_pause =
            crate::budget_pause::budget_pause(&mut conn, id, video_budget, spent).await?;
        let out_of_credit = if status == ProductionStatus::Failed {
            crate::out_of_credit::read(&mut conn, id, &row).await?
        } else {
            None
        };
        drop(conn);
        Ok(Some(Production {
            id,
            niche: NicheId::from(row.try_get::<i64, _>("niche_id")?),
            niche_name: row.try_get("niche_name")?,
            idea: row.try_get("idea")?,
            format: parse_format(&aspect_ratio, duration_seconds)?,
            video_budget,
            narrator_voice: narrator_voice(&row)?,
            dry_run,
            visual_source: {
                let source: String = row.try_get("visual_source")?;
                crate::VisualSource::from_slug(&source)
                    .ok_or_else(|| Error::Internal(format!("unknown visual source {source:?}")))?
            },
            status,
            step,
            steps,
            error: row.try_get("error")?,
            out_of_credit,
            spent,
            paused,
            budget_pause,
            claude_paused_until: if status == ProductionStatus::Running {
                row.try_get("claude_limit_until")?
            } else {
                None
            },
            final_video: final_video.map(|key| self.assets.path(id, &key)),
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        }))
    }

    /// The activity log of the Production `id`, newest first.
    pub async fn production_activity(&self, id: ProductionId) -> Result<Vec<Activity>, Error> {
        let rows = sqlx::query(
            "SELECT step, message, at FROM production_events \
             WHERE production_id = $1 ORDER BY id DESC",
        )
        .bind(id.0)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let step: String = row.try_get("step")?;
                Ok(Activity {
                    at: row.try_get("at")?,
                    step: Step::from_slug(&step)
                        .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?,
                    message: row.try_get("message")?,
                })
            })
            .collect()
    }

    /// Every charge recorded against the Production `id`, oldest first.
    pub async fn production_spending(&self, id: ProductionId) -> Result<Vec<SpendingEntry>, Error> {
        Ok(Ledger::new(self.pool.clone())
            .production_entries(id.0)
            .await?)
    }
}
