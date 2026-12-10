//! Render: a coded Niche's Coded Scenes rendered at the Format's
//! full resolution (see [`coded::render`](super::coded::render)). A
//! generated Niche has nothing to render and passes at once.

use super::{StepContext, StepError, StepOutcome, coded};

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    if ctx.production.niche.style.visual_source.is_coded() {
        // Boxed, like Visuals: a Chromium render's future is large.
        Box::pin(coded::render(ctx)).await
    } else {
        Ok(StepOutcome::Advance {
            detail: "Tanpa render · visual hasil generate".into(),
        })
    }
}
