//! The budget decision pause (US 67): even with every Scene Downgraded to
//! an Animated Still, the estimate is over the Video Budget, so the
//! Production waits for the Operator, even on Autopilot. The Operator
//! raises the budget for this Production only, goes back to the Story Gate
//! to shorten the Story, or cancels the Production.
//!
//! The pipeline pauses through `StepOutcome::BudgetPause` (see
//! `pipeline::visuals`); [`pause`] records it, [`Studio::decide_budget`]
//! answers it.

use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use crate::pipeline::{self, Step};
use crate::telegram::{NotificationEvent, notify};
use crate::{Cost, Error, ProductionId, ProductionStatus, StepState, Studio, Usd};

/// A Production paused for the Operator's budget decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetPause {
    /// The step that paused: the Storyboard (planning the visuals) or the
    /// Visuals (before the Motion Clips).
    pub step: Step,
    /// The estimate with every Scene that can be an Animated Still.
    pub estimate: Cost,
    /// The Production's Video Budget.
    pub video_budget: Usd,
    /// The Niche's default Video Budget, which a raise leaves alone.
    pub niche_budget: Usd,
    /// What the Production has spent.
    pub spent: Cost,
    /// Scenes still planned as Motion Clips, and all Scenes.
    pub motion_clips: u32,
    pub scenes: u32,
    /// The budget a raise suggests: the estimate, rounded up to the next
    /// half dollar.
    pub raise_to: Usd,
}

/// The Operator's answer to a [`BudgetPause`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetDecision {
    /// Raise the Video Budget of this Production only to the amount and go
    /// on; the Niche's default stays.
    RaiseBudget(Usd),
    /// Go back to the Story Gate, to shorten the Story there.
    BackToStoryGate,
    /// End the Production; what it spent is not refunded.
    Cancel,
}

#[derive(Debug, thiserror::Error)]
pub enum BudgetDecisionError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production is not paused for a budget decision")]
    NotPaused,
    #[error("the Video Budget must cover the estimate of {estimate}")]
    BudgetTooLow { estimate: Cost },
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for BudgetDecisionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// `estimate` rounded up to the next half dollar.
fn half_dollar_above(estimate: Cost) -> Usd {
    const HALF_DOLLAR: i64 = 500_000;
    let halves = (estimate.micros().max(0) + HALF_DOLLAR - 1) / HALF_DOLLAR;
    Usd::from_cents(halves.max(1) * 50)
}

/// Pauses `production` at `step` for a budget decision, within the
/// caller's transaction: the estimate is over the Video Budget even with
/// every Scene Downgraded.
pub(crate) async fn pause(
    tx: &mut PgConnection,
    production: ProductionId,
    step: Step,
    estimate: Cost,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    pipeline::set_step_state(
        tx,
        production,
        step,
        StepState::Waiting,
        Some("Keputusan biaya"),
        now,
    )
    .await?;
    let budget: i64 = sqlx::query_scalar(
        "UPDATE productions SET status = 'waiting', budget_pause_estimate_micros = $2, \
         updated_at = $3 WHERE id = $1 RETURNING video_budget_cents",
    )
    .bind(production.get())
    .bind(estimate.micros())
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;
    let message = format!(
        "Menunggu keputusan biaya: perkiraan {estimate} melebihi Video Budget {} meski semua \
         Scene sudah Animated Still (Autopilot tidak berlaku)",
        Usd::from_cents(budget)
    );
    pipeline::log_event(tx, production, step, &message, now).await?;
    notify(tx, production, NotificationEvent::BudgetPause, now).await?;
    // A Production waiting for the Operator does not hold a place.
    pipeline::admit(tx, now).await
}

/// The budget decision `production` waits for, if any. `video_budget` and
/// `spent` are the Production's.
pub(crate) async fn budget_pause(
    conn: &mut PgConnection,
    production: ProductionId,
    video_budget: Usd,
    spent: Cost,
) -> Result<Option<BudgetPause>, Error> {
    let row = sqlx::query(
        "SELECT p.budget_pause_estimate_micros, p.step, n.video_budget_cents AS niche_budget, \
         (SELECT count(*) FROM scenes s WHERE s.production_id = p.id) AS scenes, \
         (SELECT count(*) FROM scenes s WHERE s.production_id = p.id \
          AND s.visual_kind = 'motion_clip') AS motion_clips \
         FROM productions p JOIN niches n ON n.id = p.niche_id \
         WHERE p.id = $1 AND p.status = 'waiting'",
    )
    .bind(production.get())
    .fetch_optional(conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let Some(estimate) = row.try_get::<Option<i64>, _>("budget_pause_estimate_micros")? else {
        return Ok(None);
    };
    let estimate = Cost::from_micros(estimate);
    let step: String = row.try_get("step")?;
    let count = |name: &str| -> Result<u32, Error> {
        Ok(u32::try_from(row.try_get::<i64, _>(name)?).unwrap_or(0))
    };
    Ok(Some(BudgetPause {
        step: Step::from_slug(&step)
            .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?,
        estimate,
        video_budget,
        niche_budget: Usd::from_cents(row.try_get("niche_budget")?),
        spent,
        motion_clips: count("motion_clips")?,
        scenes: count("scenes")?,
        raise_to: half_dollar_above(estimate),
    }))
}

impl Studio {
    /// Answers the budget decision the Production `id` waits for.
    pub async fn decide_budget(
        &self,
        id: ProductionId,
        decision: BudgetDecision,
    ) -> Result<(), BudgetDecisionError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT status, step, budget_pause_estimate_micros, video_budget_cents \
             FROM productions WHERE id = $1 FOR UPDATE",
        )
        .bind(id.get())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(BudgetDecisionError::ProductionNotFound)?;
        let status: String = row.try_get("status")?;
        let estimate: Option<i64> = row.try_get("budget_pause_estimate_micros")?;
        let (true, Some(estimate)) = (status == ProductionStatus::Waiting.code(), estimate) else {
            return Err(BudgetDecisionError::NotPaused);
        };
        let estimate = Cost::from_micros(estimate);
        let step: String = row.try_get("step")?;
        let step = Step::from_slug(&step)
            .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?;

        match decision {
            BudgetDecision::RaiseBudget(budget) => {
                if Cost::from_cents(budget.cents()) < estimate {
                    return Err(BudgetDecisionError::BudgetTooLow { estimate });
                }
                let before = Usd::from_cents(row.try_get("video_budget_cents")?);
                sqlx::query(
                    "UPDATE productions SET video_budget_cents = $2, \
                     budget_pause_estimate_micros = NULL WHERE id = $1",
                )
                .bind(id.get())
                .bind(budget.cents())
                .execute(&mut *tx)
                .await?;
                reset_steps(&mut tx, id, &[step]).await?;
                let message = format!(
                    "Video Budget Produksi ini dinaikkan dari {before} ke {budget} oleh Operator \
                     (default Niche tetap)"
                );
                pipeline::log_event(&mut tx, id, step, &message, now).await?;
                pipeline::queue_production(&mut tx, id, step, now).await?;
            }
            BudgetDecision::BackToStoryGate => {
                let later: Vec<Step> = Step::ALL
                    .into_iter()
                    .skip_while(|each| *each != Step::Voices)
                    .take_while(|each| *each != Step::Music)
                    .collect();
                reset_steps(&mut tx, id, &later).await?;
                pipeline::set_step_state(
                    &mut tx,
                    id,
                    Step::Story,
                    StepState::Waiting,
                    Some("Dipersingkat demi Video Budget"),
                    now,
                )
                .await?;
                sqlx::query(
                    "UPDATE productions SET step = $2, budget_pause_estimate_micros = NULL, \
                     first_estimate_micros = NULL, updated_at = $3 WHERE id = $1",
                )
                .bind(id.get())
                .bind(Step::Story.slug())
                .bind(now)
                .execute(&mut *tx)
                .await?;
                pipeline::log_event(
                    &mut tx,
                    id,
                    Step::Story,
                    "Kembali ke Story Gate untuk mempersingkat Story demi Video Budget",
                    now,
                )
                .await?;
            }
            BudgetDecision::Cancel => {
                sqlx::query(
                    "UPDATE productions SET status = 'cancelled', \
                     budget_pause_estimate_micros = NULL, updated_at = $2, finished_at = $2 \
                     WHERE id = $1",
                )
                .bind(id.get())
                .bind(now)
                .execute(&mut *tx)
                .await?;
                pipeline::set_step_state(
                    &mut tx,
                    id,
                    step,
                    StepState::Failed,
                    Some("Produksi dibatalkan"),
                    now,
                )
                .await?;
                pipeline::log_event(
                    &mut tx,
                    id,
                    step,
                    "Produksi dibatalkan oleh Operator di keputusan biaya",
                    now,
                )
                .await?;
            }
        }
        tx.commit().await?;
        tracing::info!(production = id.get(), ?decision, "budget decision");
        Ok(())
    }
}

/// Puts `steps` of `production` back to not started.
async fn reset_steps(
    tx: &mut PgConnection,
    production: ProductionId,
    steps: &[Step],
) -> Result<(), sqlx::Error> {
    let slugs: Vec<&str> = steps.iter().map(|step| step.slug()).collect();
    sqlx::query(
        "UPDATE production_steps SET state = 'pending', detail = NULL, started_at = NULL, \
         finished_at = NULL, retries = 0 WHERE production_id = $1 AND step = ANY($2)",
    )
    .bind(production.get())
    .bind(&slugs)
    .execute(tx)
    .await?;
    Ok(())
}
