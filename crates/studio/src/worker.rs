//! Running queued jobs. The `work` role loops over [`Studio::work_once`];
//! tests drive the queue deterministically with [`Studio::work_until_idle`].

use std::time::Duration;

use queue::{Job, Queue};
use time::OffsetDateTime;

use crate::{Error, Studio, pipeline, recurring_characters};

/// How long a claimed job stays this worker's without a heartbeat.
pub const JOB_LEASE: Duration = Duration::from_secs(600);

/// How often a worker renews the lease of the job it is running.
const HEARTBEAT: Duration = Duration::from_secs(60);

impl Studio {
    /// Claims one due job and runs it to the end. False when no job was
    /// due. While the month's spending has reached the Monthly Spending
    /// Limit, jobs that spend money stay in the queue (checked in the claim
    /// transaction, ADR-0003), except steps whose calls are all free while
    /// Claude runs on the subscription ([`Studio::unheld_jobs`]).
    pub async fn work_once(&self) -> Result<bool, Error> {
        let queue = Queue::new(self.pool.clone());
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let may_spend = !ledger::limit_reached(&mut tx, now).await?;
        let unheld = if may_spend {
            None
        } else {
            self.unheld_jobs().await?
        };
        let claimed = Queue::claim(&mut tx, now, JOB_LEASE, may_spend, unheld.as_ref()).await?;
        tx.commit().await?;
        let Some(job) = claimed else {
            return Ok(false);
        };
        let work = self.run_job(&job);
        tokio::pin!(work);
        let mut heartbeat = tokio::time::interval(HEARTBEAT);
        heartbeat.tick().await;
        loop {
            tokio::select! {
                result = &mut work => return result.map(|()| true),
                _ = heartbeat.tick() => {
                    let until = self.clock.now()
                        + time::Duration::try_from(JOB_LEASE).unwrap_or(time::Duration::HOUR);
                    if let Err(error) = queue.extend(&job, until).await {
                        tracing::warn!(job = job.id.get(), %error, "could not renew job lease");
                    }
                }
            }
        }
    }

    /// Runs jobs until none is due at the clock's current time.
    pub async fn work_until_idle(&self) -> Result<(), Error> {
        while self.work_once().await? {}
        Ok(())
    }

    /// When the next waiting job becomes due, if any job is waiting.
    pub async fn next_job_due(&self) -> Result<Option<OffsetDateTime>, Error> {
        Ok(Queue::new(self.pool.clone()).next_due().await?)
    }

    async fn run_job(&self, job: &Job) -> Result<(), Error> {
        match job.kind.as_str() {
            pipeline::ADVANCE => self.advance(job).await,
            pipeline::REGENERATE_STILL => {
                self.regenerate_now(job, pipeline::Regeneration::Still)
                    .await
            }
            pipeline::REGENERATE_REFERENCE => {
                self.regenerate_now(job, pipeline::Regeneration::Reference)
                    .await
            }
            pipeline::REWRITE_BRIEFS => {
                self.regenerate_now(job, pipeline::Regeneration::Briefs)
                    .await
            }
            pipeline::REVISE_SCENE => self.revise_scene_now(job).await,
            recurring_characters::CHARACTER_REFERENCE => {
                self.make_character_reference_now(job).await
            }
            other => {
                self.fail_job(job, &format!("unknown job kind {other:?}"))
                    .await
            }
        }
    }
}
