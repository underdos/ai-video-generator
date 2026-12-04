//! The Productions dashboard (S1-09, US 86, 91): every Production with its
//! status, step, progress, and cost; the counts on the stat tiles; and the
//! live stream of Production changes.

use ledger::Ledger;
use sqlx::Row;
use sqlx::postgres::PgListener;
use time::{Date, Month, OffsetDateTime, Time};

use crate::pipeline::Step;
use crate::productions::parse_format;
use crate::{Cost, Error, Format, NicheId, ProductionId, ProductionStatus, StepState, Studio};

/// The `LISTEN/NOTIFY` channel that carries the id of every Production that
/// changed (its status, steps, activity log, Scenes, files, or spending).
pub const PRODUCTION_UPDATES: &str = "production_updates";

/// One Production in the dashboard list.
#[derive(Debug, Clone, PartialEq)]
pub struct ProductionSummary {
    pub id: ProductionId,
    pub niche: NicheId,
    pub niche_name: String,
    /// The Idea; empty while trend research has not had one chosen.
    pub idea: String,
    pub format: Format,
    pub dry_run: bool,
    pub status: ProductionStatus,
    /// The step the Production is at, and where that step stands.
    pub step: Step,
    pub step_state: StepState,
    /// The step's note, e.g. `Line 3 dari 14`, or its error.
    pub step_detail: Option<String>,
    /// How many of the pipeline steps are done.
    pub steps_done: u32,
    /// What it has spent so far, from the ledger.
    pub spent: Cost,
    /// Asset key of the first Scene's still, once made.
    pub thumbnail: Option<String>,
    pub error: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// The dashboard's stat tiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionStats {
    /// Productions running now (at most two).
    pub running: u32,
    /// Of those, Dry Runs.
    pub running_dry_runs: u32,
    /// Productions waiting in line for a place to run.
    pub queued: u32,
    /// Productions waiting for the Operator at a Review Gate.
    pub waiting: u32,
    /// How many wait at each gate's step, in pipeline order.
    pub waiting_at: Vec<(Step, u32)>,
    /// Productions finished in the current calendar month (UTC).
    pub done_this_month: u32,
    /// Productions finished in the calendar month before.
    pub done_last_month: u32,
    /// Everything charged in the current calendar month (UTC).
    pub spent_this_month: Cost,
}

/// Production changes as they happen: see [`Studio::production_updates`].
pub struct ProductionUpdates(PgListener);

impl ProductionUpdates {
    /// Waits for the next change and returns the Production it touched.
    /// After a lost connection it reconnects; changes made meanwhile are
    /// not reported.
    pub async fn next(&mut self) -> Result<ProductionId, Error> {
        loop {
            let notification = self.0.recv().await?;
            if let Ok(id) = notification.payload().parse::<i64>() {
                return Ok(ProductionId::from(id));
            }
        }
    }
}

/// The first instant of the month of `now`, and of the month after.
fn month_of(now: OffsetDateTime) -> (OffsetDateTime, OffsetDateTime) {
    let now = now.to_offset(time::UtcOffset::UTC);
    let start = |year: i32, month: Month| {
        Date::from_calendar_date(year, month, 1)
            .map(|date| date.with_time(Time::MIDNIGHT).assume_utc())
    };
    let (next_year, next_month) = match now.month() {
        Month::December => (now.year() + 1, Month::January),
        month => (now.year(), month.next()),
    };
    match (start(now.year(), now.month()), start(next_year, next_month)) {
        (Ok(from), Ok(until)) => (from, until),
        _ => (now, now),
    }
}

impl Studio {
    /// Every Production, newest first; only the Niche `niche`'s when given.
    pub async fn productions(
        &self,
        niche: Option<NicheId>,
    ) -> Result<Vec<ProductionSummary>, Error> {
        let rows = sqlx::query(
            "SELECT p.id, p.niche_id, n.name AS niche_name, COALESCE(i.text, '') AS idea, \
             p.dry_run, p.aspect_ratio, p.duration_seconds, p.status, p.step, p.error, \
             p.created_at, p.updated_at, s.state AS step_state, s.detail AS step_detail, \
             (SELECT count(*) FROM production_steps d \
              WHERE d.production_id = p.id AND d.state = 'done') AS steps_done, \
             (SELECT COALESCE(sum(cost_micros), 0)::BIGINT FROM spending \
              WHERE production_id = p.id) AS spent_micros, \
             (SELECT still_asset FROM scenes \
              WHERE production_id = p.id AND still_asset IS NOT NULL \
              ORDER BY position LIMIT 1) AS thumbnail \
             FROM productions p JOIN niches n ON n.id = p.niche_id \
             LEFT JOIN ideas i ON i.id = p.idea_id \
             LEFT JOIN production_steps s ON s.production_id = p.id AND s.step = p.step \
             WHERE $1::BIGINT IS NULL OR p.niche_id = $1 \
             ORDER BY p.id DESC",
        )
        .bind(niche.map(NicheId::get))
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let status: String = row.try_get("status")?;
                let step: String = row.try_get("step")?;
                let step_state: Option<String> = row.try_get("step_state")?;
                let steps_done: i64 = row.try_get("steps_done")?;
                Ok(ProductionSummary {
                    id: ProductionId::from(row.try_get::<i64, _>("id")?),
                    niche: NicheId::from(row.try_get::<i64, _>("niche_id")?),
                    niche_name: row.try_get("niche_name")?,
                    idea: row.try_get("idea")?,
                    format: parse_format(
                        &row.try_get::<String, _>("aspect_ratio")?,
                        row.try_get("duration_seconds")?,
                    )?,
                    dry_run: row.try_get("dry_run")?,
                    status: ProductionStatus::from_code(&status)
                        .ok_or_else(|| Error::Internal(format!("unknown status {status:?}")))?,
                    step: Step::from_slug(&step)
                        .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?,
                    step_state: step_state
                        .as_deref()
                        .and_then(StepState::from_code)
                        .unwrap_or(StepState::Pending),
                    step_detail: row.try_get("step_detail")?,
                    steps_done: u32::try_from(steps_done).unwrap_or(0),
                    spent: Cost::from_micros(row.try_get("spent_micros")?),
                    thumbnail: row.try_get("thumbnail")?,
                    error: row.try_get("error")?,
                    created_at: row.try_get("created_at")?,
                    updated_at: row.try_get("updated_at")?,
                })
            })
            .collect()
    }

    /// The counts on the dashboard's stat tiles.
    pub async fn production_stats(&self) -> Result<ProductionStats, Error> {
        let (from, until) = month_of(self.clock.now());
        let (last_month, _) = month_of(from - time::Duration::SECOND);
        let row = sqlx::query(
            "SELECT count(*) FILTER (WHERE status = 'running') AS running, \
             count(*) FILTER (WHERE status = 'running' AND dry_run) AS running_dry_runs, \
             count(*) FILTER (WHERE status = 'queued') AS queued, \
             count(*) FILTER (WHERE status = 'waiting') AS waiting, \
             count(*) FILTER (WHERE status = 'done' AND finished_at >= $1 \
                              AND finished_at < $2) AS done_this_month, \
             count(*) FILTER (WHERE status = 'done' AND finished_at >= $3 \
                              AND finished_at < $1) AS done_last_month \
             FROM productions",
        )
        .bind(from)
        .bind(until)
        .bind(last_month)
        .fetch_one(&self.pool)
        .await?;
        let count = |column: &str| -> Result<u32, Error> {
            let count: i64 = row.try_get(column)?;
            Ok(u32::try_from(count).unwrap_or(u32::MAX))
        };
        let waiting_rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT step, count(*) FROM productions WHERE status = 'waiting' GROUP BY step",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut waiting_at: Vec<(Step, u32)> = waiting_rows
            .into_iter()
            .filter_map(|(step, count)| Some((Step::from_slug(&step)?, u32::try_from(count).ok()?)))
            .collect();
        waiting_at.sort_by_key(|(step, _)| Step::ALL.iter().position(|each| each == step));
        Ok(ProductionStats {
            running: count("running")?,
            running_dry_runs: count("running_dry_runs")?,
            queued: count("queued")?,
            waiting: count("waiting")?,
            waiting_at,
            done_this_month: count("done_this_month")?,
            done_last_month: count("done_last_month")?,
            spent_this_month: Ledger::new(self.pool.clone())
                .total_between(from, until)
                .await?,
        })
    }

    /// Starts listening for Production changes. Each listener holds one
    /// database connection, so a server shares one among its pages.
    pub async fn production_updates(&self) -> Result<ProductionUpdates, Error> {
        let mut listener = PgListener::connect_with(&self.pool).await?;
        listener.listen(PRODUCTION_UPDATES).await?;
        Ok(ProductionUpdates(listener))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i32, month: Month, day: u8, hour: u8) -> OffsetDateTime {
        Date::from_calendar_date(year, month, day)
            .unwrap()
            .with_hms(hour, 0, 0)
            .unwrap()
            .assume_utc()
    }

    #[test]
    fn a_month_runs_from_its_first_day_to_the_next_months() {
        assert_eq!(
            month_of(at(2026, Month::December, 2, 10)),
            (
                at(2026, Month::December, 1, 0),
                at(2027, Month::January, 1, 0)
            )
        );
        assert_eq!(
            month_of(at(2026, Month::February, 28, 23)),
            (
                at(2026, Month::February, 1, 0),
                at(2026, Month::March, 1, 0)
            )
        );
    }
}
