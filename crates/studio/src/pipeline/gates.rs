//! Review Gates: where a step pauses for the Operator.
//!
//! [`review`] ends a step at its gate: the Idea (for researched Ideas),
//! Story, and Storyboard Gates wait for the Operator, unless the Niche has
//! the gate on Autopilot (US 16, 41). The Coded Scenes Gate ends Visuals of a
//! coded Niche's Production (spec #75). On Autopilot the gate approves itself
//! (the top-scored Idea, a Story that passes the Content Rules, the
//! Storyboard as made) and the activity log records it; a Story that breaks
//! the Content Rules still waits. A Storyboard with Downgraded Scenes passes
//! too, and the log names the Downgrades; only the budget pause (everything
//! Downgraded and still over budget) waits for the Operator.
//! A reopened Production passes its gates on their own: the Operator chose
//! what changes when reopening it.
//! Answering a waiting gate goes through [`pass`]: the step is done and the
//! next one is queued, in the caller's transaction.

use sqlx::PgConnection;
use time::OffsetDateTime;

use super::{Step, StepContext, StepError, StepOutcome, idea, log_event, set_step_state, story};
use crate::{GateMode, ProductionId, StepState};

/// A Review Gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gate {
    Idea,
    Story,
    /// Where the Operator records the Recorded Lines. Never on Autopilot.
    Recording,
    Storyboard,
    /// After Visuals of a coded Niche's Production: the Operator plays every
    /// Coded Scene and approves the set before it is rendered.
    CodedScenes,
}

impl Gate {
    pub const ALL: [Gate; 5] = [
        Gate::Idea,
        Gate::Story,
        Gate::Recording,
        Gate::Storyboard,
        Gate::CodedScenes,
    ];

    /// Stable identifier (its step's slug), stored with notifications.
    pub fn slug(self) -> &'static str {
        self.step().slug()
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|gate| gate.slug() == slug)
    }

    /// Its name in the UI.
    pub fn label(self) -> &'static str {
        match self {
            Gate::Idea => "Idea Gate",
            Gate::Story => "Story Gate",
            Gate::Recording => "Recording Gate",
            Gate::Storyboard => "Storyboard Gate",
            Gate::CodedScenes => "Coded Scenes Gate",
        }
    }

    /// The step that ends at this gate.
    pub fn step(self) -> Step {
        match self {
            Gate::Idea => Step::Idea,
            Gate::Story => Step::Story,
            Gate::Recording => Step::Recording,
            Gate::Storyboard => Step::Storyboard,
            Gate::CodedScenes => Step::Visuals,
        }
    }
}

/// Ends a step at `gate`. `detail` is the step's note.
pub(super) async fn review(
    ctx: &StepContext<'_>,
    gate: Gate,
    detail: String,
) -> Result<StepOutcome, StepError> {
    if ctx.production.reopens > 0 {
        // The Operator chose what changes when reopening; there is nothing
        // left for them to review.
        ctx.log(format!("{} dilewati · Produksi dibuka ulang", gate.label()))
            .await?;
        return Ok(StepOutcome::Advance { detail });
    }
    if ctx.production.niche.review_gates.mode(gate) == GateMode::Manual {
        return Ok(StepOutcome::Wait { gate, detail });
    }
    let passed = match gate {
        Gate::Idea => idea::choose_top_idea(ctx, gate.label()).await?,
        Gate::Story => story::passes_content_rules(ctx, gate.label()).await?,
        // Only the Operator can record their voice; the Recording step
        // waits without asking here.
        Gate::Recording => false,
        Gate::Storyboard => {
            // A Downgrade already fixed the budget overrun (US 66): note it
            // and go on. Only an overrun no Downgrade can fix pauses, as a
            // budget decision before the gate.
            let message = match super::visuals::downgraded(ctx).await? {
                0 => format!("{} lolos otomatis (Autopilot)", gate.label()),
                count => format!(
                    "{} lolos otomatis (Autopilot) · {count} Scene di-Downgrade ke \
                     Animated Still demi Video Budget",
                    gate.label()
                ),
            };
            ctx.log(message).await?;
            true
        }
        Gate::CodedScenes => {
            ctx.log(format!("{} lolos otomatis (Autopilot)", gate.label()))
                .await?;
            true
        }
    };
    if passed {
        let mut conn = ctx.pool().acquire().await?;
        let event = crate::telegram::NotificationEvent::AutopilotPassed(gate);
        crate::telegram::notify(&mut conn, ctx.production.id, event, ctx.now()).await?;
        if gate == Gate::CodedScenes {
            let event = crate::telegram::NotificationEvent::CodedAutopilot;
            crate::telegram::notify(&mut conn, ctx.production.id, event, ctx.now()).await?;
        }
    }
    Ok(if passed {
        StepOutcome::Advance { detail }
    } else {
        StepOutcome::Wait { gate, detail }
    })
}

/// Passes `gate`, where `production` waits: its step is done, the
/// Production moves to the next step and gets in line to run it, and `message` goes to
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
    log_event(tx, production, step, message, now).await?;
    let next = step.next().unwrap_or(step);
    super::places::queue(tx, production, next, now).await
}
