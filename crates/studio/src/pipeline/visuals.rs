//! Step 5, visuals: the cost estimate, Downgrade, and the visual of every
//! Scene. In Slice 1 every Scene is an Animated Still made from its still
//! at assembly, so nothing is generated or paid for here; Motion Clips,
//! the Video Budget estimate, and the Quality Check extend this step.

use super::{StepContext, StepError, StepOutcome};

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let scenes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM scenes WHERE production_id = $1 AND visual_kind = 'animated_still'",
    )
    .bind(ctx.production.id.get())
    .fetch_one(ctx.pool())
    .await?;
    let detail = format!("{scenes} Animated Still");
    ctx.log(format!("{detail} siap digabung")).await?;
    Ok(StepOutcome::Advance { detail })
}
