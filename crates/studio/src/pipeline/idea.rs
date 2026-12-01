//! Step 1, idea selection: the Production's Idea is chosen. A manual Idea
//! is chosen by starting the Production; research adds proposed Ideas here.

use super::gates::{self, Gate};
use super::{StepContext, StepError, StepOutcome};

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    ctx.log(format!("Idea dipilih: {}", ctx.production.idea))
        .await?;
    gates::review(ctx, Gate::Idea, "Manual".into()).await
}
