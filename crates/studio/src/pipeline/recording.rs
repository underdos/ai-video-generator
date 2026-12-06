//! Step 3, the Recording Gate: a Production with Recorded Lines (Lines
//! spoken in the Operator's own voice) waits here until the Operator has
//! recorded every one of them (see `recording_gate.rs`). Autopilot never
//! passes it, and a reopened Production waits too when a Recorded Line
//! lost its take. Without Recorded Lines the step passes at once.

use super::{Gate, StepContext, StepError, StepOutcome};
use crate::recording_gate::recording_progress;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let mut conn = ctx.pool().acquire().await?;
    let progress = recording_progress(&mut conn, ctx.production.id, &ctx.production.niche).await?;
    if progress.recorded == 0 {
        return Ok(StepOutcome::Advance {
            detail: "Tanpa Line rekaman".into(),
        });
    }
    if progress.missing == 0 {
        return Ok(StepOutcome::Advance {
            detail: format!("{} Line direkam", progress.recorded),
        });
    }
    Ok(StepOutcome::Wait {
        gate: Gate::Recording,
        detail: format!(
            "{} dari {} Line menunggu rekaman",
            progress.missing, progress.recorded
        ),
    })
}
