//! The line of Productions (US 35, 36): at most [`MAX_RUNNING`] Productions
//! run at once; the rest wait in line, oldest first.
//!
//! A Production holds one of the places while its status is `running`,
//! from the moment it is let in until it pauses at a Review Gate, finishes,
//! or fails. Only [`admit`] lets one in, and only it enqueues the job that
//! runs a waiting Production's step, so a Production in line has no job.
//! Every change that frees a place or puts a Production in line calls
//! [`admit`] in the same transaction.

use queue::Queue;
use sqlx::PgConnection;
use time::OffsetDateTime;

use super::{Step, advance_job};
use crate::ProductionId;

/// How many Productions run at once.
pub const MAX_RUNNING: i64 = 2;

/// Serialises decisions about the places (`pg_advisory_xact_lock` key), so
/// two transactions never both fill the last free place.
const PLACES_LOCK: i64 = 0x5052_4f44_4c49_4e45;

/// Puts `production` in line at `step` and lets in whoever is next.
pub(crate) async fn queue(
    tx: &mut PgConnection,
    production: ProductionId,
    step: Step,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE productions SET status = 'queued', step = $2, updated_at = $3 WHERE id = $1",
    )
    .bind(production.get())
    .bind(step.slug())
    .bind(now)
    .execute(&mut *tx)
    .await?;
    admit(tx, now).await
}

/// Lets Productions in line run, oldest first, while places are free, and
/// enqueues the job that runs each one's step.
pub(crate) async fn admit(tx: &mut PgConnection, now: OffsetDateTime) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(PLACES_LOCK)
        .execute(&mut *tx)
        .await?;
    let running: i64 =
        sqlx::query_scalar("SELECT count(*) FROM productions WHERE status = 'running'")
            .fetch_one(&mut *tx)
            .await?;
    let free = MAX_RUNNING - running;
    if free <= 0 {
        return Ok(());
    }
    // A row another transaction holds is skipped: that transaction admits
    // again when it is done with it.
    let admitted: Vec<(i64, String, bool)> = sqlx::query_as(
        "UPDATE productions SET status = 'running', updated_at = $2 \
         WHERE id IN (SELECT id FROM productions WHERE status = 'queued' \
                      ORDER BY id LIMIT $1 FOR UPDATE SKIP LOCKED) \
         RETURNING id, step, dry_run",
    )
    .bind(free)
    .bind(now)
    .fetch_all(&mut *tx)
    .await?;
    for (id, step, dry_run) in admitted {
        let step = Step::from_slug(&step).unwrap_or(Step::ALL[0]);
        Queue::enqueue(tx, &advance_job(ProductionId::from(id), step, dry_run, now)).await?;
    }
    Ok(())
}
