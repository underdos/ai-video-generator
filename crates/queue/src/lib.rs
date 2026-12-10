//! The Postgres job queue (ADR-0003).
//!
//! Jobs are rows in `jobs`. A worker claims the oldest due job with
//! `FOR UPDATE SKIP LOCKED`, so concurrent workers never claim the same job,
//! and holds it under a lease. A finished job is completed (in the same
//! transaction as whatever it produced, so follow-up jobs and results commit
//! together), retried later with backoff, or failed. A job whose worker died
//! is claimed again once its lease runs out.
//!
//! A job may be marked as one that spends money ([`NewJob::spending`]).
//! The worker claims such jobs only while spending is allowed, a decision
//! it makes in the claim's own transaction (the Monthly Spending Limit,
//! ADR-0003); held jobs simply wait in the queue. The worker may name
//! spending jobs that run anyway ([`Unheld`]), because what they spend
//! is free right now.
//!
//! The queue is generic: it knows job kinds and JSON payloads, not what they
//! mean. Studio decides what a kind does. Time comes from the caller, so
//! backoff and leases follow Studio's (injectable) clock.

use std::time::Duration;

use db::PgPool;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

/// Spending jobs that may be claimed while spending is held: jobs of
/// `kinds` whose payload contains one of `payloads` (JSON containment,
/// `@>`).
#[derive(Debug, Clone, PartialEq)]
pub struct Unheld {
    /// The job kinds the payloads are for.
    pub kinds: Vec<String>,
    pub payloads: Vec<serde_json::Value>,
}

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
    /// Whether running it may spend money.
    pub spends: bool,
}

impl NewJob {
    /// A job due at `now` that spends no money.
    pub fn new(kind: impl Into<String>, payload: serde_json::Value, now: OffsetDateTime) -> Self {
        Self {
            kind: kind.into(),
            payload,
            run_at: now,
            spends: false,
        }
    }

    /// Marks whether running the job may spend money.
    pub fn spending(mut self, spends: bool) -> Self {
        self.spends = spends;
        self
    }
}

/// A claimed job.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub id: JobId,
    pub kind: String,
    pub payload: serde_json::Value,
    /// This claim's number, from 1. A claim that ended in a worker crash
    /// counts too.
    pub attempt: i32,
}

/// How a job that failed in a way worth retrying is tried again: at most
/// `max_attempts` claims in all, waiting `first_backoff` after the first
/// failure and twice as long after each further one, up to `max_backoff`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_attempts: i32,
    pub first_backoff: Duration,
    pub max_backoff: Duration,
}

impl Default for RetryPolicy {
    /// 5 attempts; 10 s, 20 s, 40 s, ... up to 10 minutes apart.
    fn default() -> Self {
        Self {
            max_attempts: 5,
            first_backoff: Duration::from_secs(10),
            max_backoff: Duration::from_secs(600),
        }
    }
}

impl RetryPolicy {
    /// The wait before retrying after failed attempt `attempt` (from 1).
    pub fn backoff(&self, attempt: i32) -> Duration {
        let exponent = u32::try_from(attempt.saturating_sub(1))
            .unwrap_or(0)
            .min(30);
        self.first_backoff
            .saturating_mul(2u32.pow(exponent))
            .min(self.max_backoff)
    }

    /// When `job` should run again after its current attempt failed, or
    /// `None` when it has used up its attempts.
    pub fn retry_at(&self, job: &Job, now: OffsetDateTime) -> Option<OffsetDateTime> {
        (job.attempt < self.max_attempts).then(|| now + to_time(self.backoff(job.attempt)))
    }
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
            "INSERT INTO jobs (kind, payload, state, run_at, spends, created_at, updated_at) \
             VALUES ($1, $2, 'queued', $3, $4, $3, $3) RETURNING id",
        )
        .bind(&job.kind)
        .bind(&job.payload)
        .bind(job.run_at)
        .bind(job.spends)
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
    /// lease) and leases it until `now + lease`, within the caller's
    /// transaction. Unless `may_spend`, jobs that spend money are passed
    /// over, except those `unheld` names.
    pub async fn claim(
        conn: &mut PgConnection,
        now: OffsetDateTime,
        lease: Duration,
        may_spend: bool,
        unheld: Option<&Unheld>,
    ) -> Result<Option<Job>, sqlx::Error> {
        let (unheld_kinds, unheld_payloads) = match unheld {
            Some(unheld) => (unheld.kinds.clone(), unheld.payloads.clone()),
            None => (Vec::new(), Vec::new()),
        };
        let row = sqlx::query(
            "UPDATE jobs SET state = 'running', attempts = attempts + 1, \
             locked_until = $2, updated_at = $1 \
             WHERE id = ( \
                 SELECT id FROM jobs \
                 WHERE ((state = 'queued' AND run_at <= $1) \
                        OR (state = 'running' AND locked_until < $1)) \
                   AND (NOT spends OR $3 \
                        OR (kind = ANY($4::text[]) AND payload @> ANY($5::jsonb[]))) \
                 ORDER BY run_at, id \
                 FOR UPDATE SKIP LOCKED \
                 LIMIT 1) \
             RETURNING id, kind, payload, attempts",
        )
        .bind(now)
        .bind(now + to_time(lease))
        .bind(may_spend)
        .bind(unheld_kinds)
        .bind(unheld_payloads)
        .fetch_optional(conn)
        .await?;
        row.map(|row| {
            Ok(Job {
                id: JobId(row.try_get("id")?),
                kind: row.try_get("kind")?,
                payload: row.try_get("payload")?,
                attempt: row.try_get("attempts")?,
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

    /// Puts `job` back in the queue, claimable from `run_at`, within the
    /// caller's transaction. False when the job is no longer this worker's,
    /// in which case the caller should roll back.
    pub async fn retry(
        conn: &mut PgConnection,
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
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(updated == 1)
    }

    /// Hands `job` back to the queue as if it had not been claimed: its
    /// attempt does not count, and it is claimable again at once (a
    /// spending job only once spending may go on), within the caller's
    /// transaction. False when the job is no longer this worker's.
    pub async fn release(
        conn: &mut PgConnection,
        job: &Job,
        now: OffsetDateTime,
    ) -> Result<bool, sqlx::Error> {
        Self::defer(conn, job, now, now).await
    }

    /// Hands `job` back to the queue like [`Queue::release`] (its attempt
    /// does not count), claimable from `run_at`, within the caller's
    /// transaction: e.g. a call that hit a usage limit until a reset time.
    /// False when the job is no longer this worker's.
    pub async fn defer(
        conn: &mut PgConnection,
        job: &Job,
        run_at: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<bool, sqlx::Error> {
        let updated = sqlx::query(
            "UPDATE jobs SET state = 'queued', locked_until = NULL, run_at = $3, \
             attempts = attempts - 1, updated_at = $4 \
             WHERE id = $1 AND attempts = $2 AND state = 'running'",
        )
        .bind(job.id.0)
        .bind(job.attempt)
        .bind(run_at)
        .bind(now)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(updated == 1)
    }

    /// Makes the queued jobs of `kind` whose payload contains `payload`
    /// (`@>`) due at `now`, e.g. jobs [deferred](Queue::defer) to a later
    /// time that may run sooner after all, and wakes listening workers
    /// when the caller's transaction commits. Returns how many moved.
    pub async fn run_now(
        conn: &mut PgConnection,
        kind: &str,
        payload: &serde_json::Value,
        now: OffsetDateTime,
    ) -> Result<u64, sqlx::Error> {
        let moved = sqlx::query(
            "UPDATE jobs SET run_at = $3, updated_at = $3 \
             WHERE kind = $1 AND payload @> $2 AND state = 'queued' AND run_at > $3",
        )
        .bind(kind)
        .bind(payload)
        .bind(now)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if moved > 0 {
            sqlx::query("SELECT pg_notify($1, $2)")
                .bind(CHANNEL)
                .bind(kind)
                .execute(&mut *conn)
                .await?;
        }
        Ok(moved)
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
        let policy = RetryPolicy::default();
        assert_eq!(policy.backoff(1), Duration::from_secs(10));
        assert_eq!(policy.backoff(2), Duration::from_secs(20));
        assert_eq!(policy.backoff(3), Duration::from_secs(40));
        assert_eq!(policy.backoff(20), Duration::from_secs(600));
        assert_eq!(policy.backoff(i32::MAX), Duration::from_secs(600));
    }

    #[test]
    fn a_job_is_retried_until_it_has_used_its_attempts() {
        let policy = RetryPolicy {
            max_attempts: 2,
            first_backoff: Duration::from_secs(30),
            max_backoff: Duration::from_secs(60),
        };
        let now = OffsetDateTime::UNIX_EPOCH;
        let job = |attempt| Job {
            id: JobId(1),
            kind: "k".into(),
            payload: serde_json::Value::Null,
            attempt,
        };
        assert_eq!(
            policy.retry_at(&job(1), now),
            Some(now + time::Duration::seconds(30))
        );
        assert_eq!(policy.retry_at(&job(2), now), None);
    }
}
