//! The Postgres job queue (ADR-0003).
//!
//! Jobs are rows in `jobs`. A worker claims the oldest due job with
//! `FOR UPDATE SKIP LOCKED`, so concurrent workers never claim the same job,
//! and holds it under a lease. A finished job is completed (in the same
//! transaction as whatever it produced, so follow-up jobs and results commit
//! together), retried later with backoff, or failed. A job whose worker died
//! is claimed again once its lease runs out.
//!
//! The queue is generic: it knows job kinds and JSON payloads, not what they
//! mean. Studio decides what a kind does. Time comes from the caller, so
//! backoff and leases follow Studio's (injectable) clock.

use std::time::Duration;

use db::PgPool;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

/// The `LISTEN/NOTIFY` channel told about every new job.
pub const CHANNEL: &str = "jobs";

/// Identifies a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId(i64);

impl JobId {
    pub fn get(self) -> i64 {
        self.0
    }
}

/// A job to enqueue.
#[derive(Debug, Clone, PartialEq)]
pub struct NewJob {
    pub kind: String,
    pub payload: serde_json::Value,
    /// Not claimable before this time.
    pub run_at: OffsetDateTime,
    /// Claims allowed before the job counts as failed.
    pub max_attempts: i32,
}

impl NewJob {
    /// A job due at `now`, with [`DEFAULT_MAX_ATTEMPTS`].
    pub fn new(kind: impl Into<String>, payload: serde_json::Value, now: OffsetDateTime) -> Self {
        Self {
            kind: kind.into(),
            payload,
            run_at: now,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
        }
    }
}

/// How many times a job is tried before it fails for good.
pub const DEFAULT_MAX_ATTEMPTS: i32 = 5;

/// A claimed job.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub id: JobId,
    pub kind: String,
    pub payload: serde_json::Value,
    /// This claim's number, from 1.
    pub attempt: i32,
    pub max_attempts: i32,
}

impl Job {
    /// Whether another attempt is allowed after this one fails.
    pub fn can_retry(&self) -> bool {
        self.attempt < self.max_attempts
    }
}

/// The wait before retrying after failed attempt `attempt` (from 1):
/// 10 s, 20 s, 40 s, ... up to 10 minutes.
pub fn backoff(attempt: i32) -> Duration {
    let exponent = u32::try_from(attempt.saturating_sub(1)).unwrap_or(0).min(6);
    Duration::from_secs(10 * 2u64.pow(exponent)).min(Duration::from_secs(600))
}

fn to_time(duration: Duration) -> time::Duration {
    time::Duration::try_from(duration).unwrap_or(time::Duration::MAX)
}

/// The job queue on one pool.
#[derive(Debug, Clone)]
pub struct Queue {
    pool: PgPool,
}

impl Queue {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Adds `job` within the caller's transaction and wakes listening workers
    /// when it commits.
    pub async fn enqueue(conn: &mut PgConnection, job: &NewJob) -> Result<JobId, sqlx::Error> {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO jobs (kind, payload, state, max_attempts, run_at, created_at, updated_at) \
             VALUES ($1, $2, 'queued', $3, $4, $4, $4) RETURNING id",
        )
        .bind(&job.kind)
        .bind(&job.payload)
        .bind(job.max_attempts)
        .bind(job.run_at)
        .fetch_one(&mut *conn)
        .await?;
        sqlx::query("SELECT pg_notify($1, $2)")
            .bind(CHANNEL)
            .bind(&job.kind)
            .execute(&mut *conn)
            .await?;
        Ok(JobId(id))
    }

    /// Claims the oldest job due at `now` (queued, or running with a lapsed
    /// lease) and leases it until `now + lease`.
    pub async fn claim(
        &self,
        now: OffsetDateTime,
        lease: Duration,
    ) -> Result<Option<Job>, sqlx::Error> {
        let row = sqlx::query(
            "UPDATE jobs SET state = 'running', attempts = attempts + 1, \
             locked_until = $2, updated_at = $1 \
             WHERE id = ( \
                 SELECT id FROM jobs \
                 WHERE (state = 'queued' AND run_at <= $1) \
                    OR (state = 'running' AND locked_until < $1) \
                 ORDER BY run_at, id \
                 FOR UPDATE SKIP LOCKED \
                 LIMIT 1) \
             RETURNING id, kind, payload, attempts, max_attempts",
        )
        .bind(now)
        .bind(now + to_time(lease))
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(Job {
                id: JobId(row.try_get("id")?),
                kind: row.try_get("kind")?,
                payload: row.try_get("payload")?,
                attempt: row.try_get("attempts")?,
                max_attempts: row.try_get("max_attempts")?,
            })
        })
        .transpose()
    }

    /// Extends the lease of `job` to `until`, while its worker is still on
    /// it. False when the job is no longer this worker's.
    pub async fn extend(&self, job: &Job, until: OffsetDateTime) -> Result<bool, sqlx::Error> {
        let updated = sqlx::query(
            "UPDATE jobs SET locked_until = $3 \
             WHERE id = $1 AND attempts = $2 AND state = 'running'",
        )
        .bind(job.id.0)
        .bind(job.attempt)
        .bind(until)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(updated == 1)
    }

    /// Marks `job` done within the caller's transaction. False when the job
    /// is no longer this worker's (its lease ran out and it was reclaimed),
    /// in which case the caller should roll back.
    pub async fn complete(
        conn: &mut PgConnection,
        job: &Job,
        now: OffsetDateTime,
    ) -> Result<bool, sqlx::Error> {
        Self::finish(conn, job, "done", None, now).await
    }

    /// Fails `job` for good with `error`.
    pub async fn fail(
        conn: &mut PgConnection,
        job: &Job,
        error: &str,
        now: OffsetDateTime,
    ) -> Result<bool, sqlx::Error> {
        Self::finish(conn, job, "failed", Some(error), now).await
    }

    /// Puts `job` back in the queue, claimable from `run_at`.
    pub async fn retry(
        &self,
        job: &Job,
        error: &str,
        run_at: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<bool, sqlx::Error> {
        let updated = sqlx::query(
            "UPDATE jobs SET state = 'queued', locked_until = NULL, run_at = $3, \
             last_error = $4, updated_at = $5 \
             WHERE id = $1 AND attempts = $2 AND state = 'running'",
        )
        .bind(job.id.0)
        .bind(job.attempt)
        .bind(run_at)
        .bind(error)
        .bind(now)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(updated == 1)
    }

    async fn finish(
        conn: &mut PgConnection,
        job: &Job,
        state: &str,
        error: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<bool, sqlx::Error> {
        let updated = sqlx::query(
            "UPDATE jobs SET state = $3, locked_until = NULL, \
             last_error = COALESCE($4, last_error), updated_at = $5 \
             WHERE id = $1 AND attempts = $2 AND state = 'running'",
        )
        .bind(job.id.0)
        .bind(job.attempt)
        .bind(state)
        .bind(error)
        .bind(now)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(updated == 1)
    }

    /// When the next queued job becomes due, if any is waiting.
    pub async fn next_due(&self) -> Result<Option<OffsetDateTime>, sqlx::Error> {
        sqlx::query_scalar("SELECT min(run_at) FROM jobs WHERE state = 'queued'")
            .fetch_one(&self.pool)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_up_to_ten_minutes() {
        assert_eq!(backoff(1), Duration::from_secs(10));
        assert_eq!(backoff(2), Duration::from_secs(20));
        assert_eq!(backoff(3), Duration::from_secs(40));
        assert_eq!(backoff(20), Duration::from_secs(600));
    }
}
