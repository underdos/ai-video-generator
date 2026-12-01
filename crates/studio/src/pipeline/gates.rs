//! Review Gates: where a step pauses for the Operator.
//!
//! A gate that [`waits`] ends its step with [`StepOutcome::Wait`]; the
//! Operator answers it through Studio (e.g. `Studio::approve_story`), which
//! marks the step done and enqueues the next one. Gates that do not wait yet
//! pass on their own. Autopilot (per Niche and gate) will make a waiting
//! gate pass on its own too.

use super::{StepContext, StepError, StepOutcome};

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
}

/// Whether `gate` pauses for the Operator.
fn waits(gate: Gate) -> bool {
    matches!(gate, Gate::Story)
}

/// Ends a step at `gate`. `detail` is the step's note.
pub(super) async fn review(
    ctx: &StepContext<'_>,
    gate: Gate,
    detail: String,
) -> Result<StepOutcome, StepError> {
    if waits(gate) {
        return Ok(StepOutcome::Wait { gate, detail });
    }
    ctx.log(format!("{} lolos otomatis", gate.label())).await?;
    Ok(StepOutcome::Advance { detail })
}
