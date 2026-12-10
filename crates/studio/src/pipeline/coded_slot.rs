//! One coded Production is in Visuals or Render at a time (spec #75, US 46):
//! Claude writes and Chromium renders Scene after Scene, and the build
//! server has few cores, so the other coded Productions wait their turn and
//! go on when the one ahead leaves the stage (it ends at the Coded Scenes
//! gate, finishes Render, pauses or fails).
//!
//! A Production is "in" the stage while its Visuals or Render step is
//! running. The check and the claim happen under one advisory lock, so two
//! workers cannot both enter.

use std::time::Duration;

use sqlx::PgConnection;

use super::Step;
use crate::ProductionId;

/// The note on a step waiting for its turn.
pub(super) const WAITING: &str = "Menunggu Production Coded Scenes lain selesai (satu per satu)";

/// How long a Production waits before it looks again.
pub(super) const RECHECK: Duration = Duration::from_secs(15);

/// Whether `step` is a stage that takes the slot.
pub(super) fn takes_slot(step: Step) -> bool {
    matches!(step, Step::Visuals | Step::Render)
}

/// Takes the slot for `production`, whose coded `step` is about to run:
/// false when another coded Production is in Visuals or Render. The slot is
/// held by the step's running state, which the caller sets in the same
/// transaction.
pub(super) async fn take(
    tx: &mut PgConnection,
    production: ProductionId,
) -> Result<bool, sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('coded-scenes-slot'))")
        .execute(&mut *tx)
        .await?;
    let busy: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM productions p \
         JOIN production_steps s ON s.production_id = p.id AND s.step = p.step \
         WHERE p.id <> $1 AND p.visual_source = 'coded' AND p.status = 'running' \
           AND p.step IN ('visuals', 'render') AND s.state = 'running')",
    )
    .bind(production.get())
    .fetch_one(tx)
    .await?;
    Ok(!busy)
}
