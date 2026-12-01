//! Review Gates: where a step pauses for the Operator.
//!
//! In the Slice 1 tracer every gate passes on its own. The gate tickets
//! make [`review`] return [`StepOutcome::Wait`] unless Autopilot is on for
//! that gate, and add the Studio commands that answer a waiting gate
//! (approve marks the step done and enqueues the next one).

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

/// Ends a step at `gate`. `detail` is the step's note once it passes.
pub(super) async fn review(
    ctx: &StepContext<'_>,
    gate: Gate,
    detail: String,
) -> Result<StepOutcome, StepError> {
    ctx.log(format!("{} lolos otomatis", gate.label())).await?;
    Ok(StepOutcome::Advance { detail })
}
