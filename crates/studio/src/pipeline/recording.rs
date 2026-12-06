//! Step 3, the Recording Gate: a Production with Recorded Lines (Lines
//! spoken in the Operator's own voice) waits here until the Operator has
//! recorded every one of them (see `recording_gate.rs`). Autopilot never
//! passes it, and a reopened Production waits too when a Recorded Line
//! lost its take. Without Recorded Lines the step passes at once.

use super::{Gate, StepContext, StepError, StepOutcome};
use crate::recording_gate::recorded_line_ids;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let mut conn = ctx.pool().acquire().await?;
    let recorded = recorded_line_ids(&mut conn, ctx.production.id, &ctx.production.niche).await?;
    if recorded.is_empty() {
        return Ok(StepOutcome::Advance {
            detail: "Tanpa Line rekaman".into(),
        });
    }
    let ids: Vec<i64> = recorded.iter().copied().collect();
    let with_take: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM lines WHERE id = ANY($1) AND voice_asset IS NOT NULL",
    )
    .bind(&ids)
    .fetch_one(&mut *conn)
    .await?;
    let missing = ids.len() - usize::try_from(with_take).unwrap_or(0);
    if missing == 0 {
        return Ok(StepOutcome::Advance {
            detail: format!("{} Line direkam", ids.len()),
        });
    }
    Ok(StepOutcome::Wait {
        gate: Gate::Recording,
        detail: format!("{missing} dari {} Line menunggu rekaman", ids.len()),
    })
}
