//! Schedules per Niche (US 33–36): the Niche Editor's *Jadwal* tab and the
//! Schedule ticker. A Niche's [`Schedule`] starts research Productions on its
//! own at its time; they go through the gates like any other (hands-off when
//! every gate is on Autopilot) and wait in line beyond the running cap.
//! The calendar itself lives in the `scheduler` crate.

use scheduler::Schedule;
use sqlx::Row;
use time::{OffsetDateTime, Time};

use crate::productions::{NewProduction, insert_production};
use crate::{Error, NicheId, ProductionId, Studio};

/// The most videos a Schedule starts per day.
pub const MAX_VIDEOS_PER_DAY: u8 = 5;

/// How many upcoming runs [`Studio::schedule`] lists.
pub const UPCOMING_RUNS: usize = 4;

/// Something wrong with a [`Schedule`] the Operator saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleProblem {
    /// Switched on without a single day.
    NoDays,
    VideosPerDayOutOfRange {
        min: u8,
        max: u8,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum SaveScheduleError {
    #[error("the Niche does not exist")]
    NotFound,
    #[error("the Schedule is not valid: {0:?}")]
    Invalid(Vec<ScheduleProblem>),
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for SaveScheduleError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// A Niche's Schedule and when it runs next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheSchedule {
    pub schedule: Schedule,
    /// The next [`UPCOMING_RUNS`] runs, earliest first; empty while the
    /// Schedule is off.
    pub upcoming: Vec<OffsetDateTime>,
}

/// Why a Schedule's run started nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The month's spending had reached the Monthly Spending Limit.
    MonthlySpendingLimit,
}

/// What one Schedule run did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduledRun {
    /// It started `productions` (running, or waiting in line).
    Started {
        niche: NicheId,
        at: OffsetDateTime,
        productions: Vec<ProductionId>,
    },
    /// It started nothing; the run is not caught up later.
    Skipped {
        niche: NicheId,
        at: OffsetDateTime,
        reason: SkipReason,
    },
}

fn problems(schedule: &Schedule) -> Vec<ScheduleProblem> {
    let mut problems = Vec::new();
    if schedule.enabled && schedule.days.is_empty() {
        problems.push(ScheduleProblem::NoDays);
    }
    if !(1..=MAX_VIDEOS_PER_DAY).contains(&schedule.videos_per_day) {
        problems.push(ScheduleProblem::VideosPerDayOutOfRange {
            min: 1,
            max: MAX_VIDEOS_PER_DAY,
        });
    }
    problems
}

fn schedule_from_row(row: &sqlx::postgres::PgRow) -> Result<Schedule, sqlx::Error> {
    Ok(Schedule {
        enabled: row.try_get("enabled")?,
        days: scheduler::Days::from_bits(u8::try_from(row.try_get::<i16, _>("days")?).unwrap_or(0)),
        start: row.try_get::<Time, _>("start_time")?,
        videos_per_day: u8::try_from(row.try_get::<i16, _>("videos_per_day")?).unwrap_or(1),
    })
}

impl Studio {
    /// Replaces the Schedule of the Niche `niche`. Runs from now on follow
    /// it; a run whose time already passed today does not start.
    pub async fn edit_schedule(
        &self,
        niche: NicheId,
        schedule: Schedule,
    ) -> Result<(), SaveScheduleError> {
        let problems = problems(&schedule);
        if !problems.is_empty() {
            return Err(SaveScheduleError::Invalid(problems));
        }
        let start = schedule
            .start
            .replace_second(0)
            .and_then(|start| start.replace_nanosecond(0))
            .unwrap_or(schedule.start);
        let saved = sqlx::query(
            "INSERT INTO niche_schedules (niche_id, enabled, days, start_time, videos_per_day, \
             updated_at) SELECT id, $2, $3, $4, $5, $6 FROM niches WHERE id = $1 \
             ON CONFLICT (niche_id) DO UPDATE SET enabled = $2, days = $3, start_time = $4, \
             videos_per_day = $5, updated_at = $6",
        )
        .bind(niche.get())
        .bind(schedule.enabled)
        .bind(i16::from(schedule.days.bits()))
        .bind(start)
        .bind(i16::from(schedule.videos_per_day))
        .bind(self.clock.now())
        .execute(&self.pool)
        .await?
        .rows_affected();
        if saved == 0 {
            return Err(SaveScheduleError::NotFound);
        }
        Ok(())
    }

    /// The Schedule of the Niche `niche` (off by default) and its next runs;
    /// `None` if the Niche does not exist.
    pub async fn schedule(&self, niche: NicheId) -> Result<Option<NicheSchedule>, Error> {
        let row = sqlx::query(
            "SELECT s.enabled, s.days, s.start_time, s.videos_per_day, s.niche_id IS NOT NULL \
             AS scheduled FROM niches n LEFT JOIN niche_schedules s ON s.niche_id = n.id \
             WHERE n.id = $1",
        )
        .bind(niche.get())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let schedule = if row.try_get("scheduled")? {
            schedule_from_row(&row)?
        } else {
            Schedule::default()
        };
        Ok(Some(NicheSchedule {
            upcoming: schedule.upcoming(self.clock.now(), UPCOMING_RUNS),
            schedule,
        }))
    }

    /// The Schedule ticker: starts every Schedule run that is due by now.
    /// Each run starts its Niche's videos per day as research Productions
    /// (in line behind the running cap), or nothing while the Monthly
    /// Spending Limit is reached. A run happens once, however often this is
    /// called and by how many processes; runs missed while nothing ticked
    /// are not caught up, except the latest.
    pub async fn run_schedules(&self) -> Result<Vec<ScheduledRun>, Error> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let rows = sqlx::query(
            "SELECT niche_id, enabled, days, start_time, videos_per_day, \
             GREATEST(updated_at, last_run_at) AS since FROM niche_schedules \
             WHERE enabled ORDER BY niche_id FOR UPDATE SKIP LOCKED",
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut due = Vec::new();
        for row in &rows {
            let schedule = schedule_from_row(row)?;
            if let Some(at) = schedule.due(row.try_get("since")?, now) {
                due.push((
                    NicheId::from(row.try_get::<i64, _>("niche_id")?),
                    schedule,
                    at,
                ));
            }
        }
        if due.is_empty() {
            // Release the row locks now: a dropped transaction rolls back
            // later, and the next tick would skip the still-locked rows.
            tx.rollback().await?;
            return Ok(Vec::new());
        }
        let halted = ledger::limit_reached(&mut tx, now).await?;
        let mut runs = Vec::new();
        for (niche_id, schedule, at) in due {
            sqlx::query("UPDATE niche_schedules SET last_run_at = $2 WHERE niche_id = $1")
                .bind(niche_id.get())
                .bind(at)
                .execute(&mut *tx)
                .await?;
            if halted {
                tracing::info!(
                    niche = niche_id.get(),
                    "Schedule run skipped: spending limit"
                );
                runs.push(ScheduledRun::Skipped {
                    niche: niche_id,
                    at,
                    reason: SkipReason::MonthlySpendingLimit,
                });
                continue;
            }
            let Some(niche) = self.niche(niche_id).await? else {
                continue;
            };
            let message = format!(
                "Produksi dimulai · Jadwal {:02}:{:02} · riset tren",
                schedule.start.hour(),
                schedule.start.minute()
            );
            let mut productions = Vec::new();
            for _ in 0..schedule.videos_per_day {
                let new = NewProduction {
                    niche: niche.id,
                    idea: None,
                    format: niche.settings.format,
                    video_budget: niche.settings.video_budget,
                    narrator_voice: None,
                    dry_run: false,
                };
                productions.push(insert_production(&mut tx, new, &message, now).await?);
            }
            tracing::info!(
                niche = niche_id.get(),
                count = productions.len(),
                "Schedule run"
            );
            runs.push(ScheduledRun::Started {
                niche: niche_id,
                at,
                productions,
            });
        }
        tx.commit().await?;
        Ok(runs)
    }
}
