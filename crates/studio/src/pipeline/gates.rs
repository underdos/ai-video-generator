//! Review Gates: where a step pauses for the Operator.
//!
//! [`review`] ends a step at its gate: the Story and Storyboard Gates wait for
//! the Operator; the gates whose tickets have not landed yet still pass on
//! their own. Autopilot (Slice 2) makes a gate pass on its own per Niche.
//! Answering a waiting gate goes through [`pass`]: the step is done and the
//! next one is queued, in the caller's transaction.

use queue::Queue;
use sqlx::PgConnection;
use time::OffsetDateTime;

use super::{Step, StepContext, StepError, StepOutcome, advance_job, log_event, set_step_state};
use crate::{ProductionId, StepState};

/// A Review Gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gate {
    Idea,
    Story,
    Storyboard,
}

impl Gate {
    /// Its name in the UI.
    pub fn label(self) -> &'static str {
        match self {
            Gate::Idea => "Idea Gate",
            Gate::Story => "Story Gate",
            Gate::Storyboard => "Storyboard Gate",
        }
    }

    /// The step that ends at this gate.
    pub fn step(self) -> Step {
        match self {
            Gate::Idea => Step::Idea,
            Gate::Story => Step::Story,
            Gate::Storyboard => Step::Storyboard,
        }
    }

    /// Whether the gate waits for the Operator.
    fn waits(self) -> bool {
        matches!(self, Gate::Story | Gate::Storyboard)
    }
}

/// Ends a step at `gate`. `detail` is the step's note.
pub(super) async fn review(
    ctx: &StepContext<'_>,
    gate: Gate,
    detail: String,
) -> Result<StepOutcome, StepError> {
    if gate.waits() {
        return Ok(StepOutcome::Wait { gate, detail });
    }
    ctx.log(format!("{} lolos otomatis", gate.label())).await?;
    Ok(StepOutcome::Advance { detail })
}

/// Passes `gate`, where `production` waits: its step is done, the
/// Production moves to the next step and queues it, and `message` goes to
/// the activity log. The caller has checked that the Production waits at
/// `gate` and holds its row locked in `tx`.
pub(crate) async fn pass(
    tx: &mut PgConnection,
    production: ProductionId,
    gate: Gate,
    message: &str,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    let step = gate.step();
    set_step_state(tx, production, step, StepState::Done, None, now).await?;
    let next = step.next().unwrap_or(step);
    sqlx::query(
        "UPDATE productions SET status = 'queued', step = $2, updated_at = $3 WHERE id = $1",
    )
    .bind(production.get())
    .bind(next.slug())
    .bind(now)
    .execute(&mut *tx)
    .await?;
    Queue::enqueue(tx, &advance_job(production, next, now)).await?;
    log_event(tx, production, step, message, now).await
}
