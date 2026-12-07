//! The spending ledger: the cost of every provider call, recorded against
//! the Production (and Niche) it was made for.
//!
//! [`record`] runs inside the caller's transaction, so a charge commits
//! together with what was bought (an asset, a Story) and a resumed
//! Production never pays twice for finished work. Queries add charges up per
//! Production, per capability, and per time range (a calendar month for the
//! Monthly Spending Limit).
//!
//! The Monthly Spending Limit lives here too: [`monthly_limit`],
//! [`set_monthly_limit`], and [`limit_reached`], which the worker runs in
//! its job-claim transaction (ADR-0003). Months are UTC calendar months
//! ([`month_of`]).
//!
//! The Video Budget decision is here as well: [`downgrade`] says how many
//! planned Motion Clips must become Animated Stills so a Production's
//! estimate (what it spent plus what its Motion Clips will cost) stays
//! within its Video Budget.

use db::PgPool;
use providers::{Capability, Cost, Provider, Tokens};
use sqlx::{PgConnection, Row};
use time::{Date, Month, OffsetDateTime, Time};

/// One provider call's cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Charge {
    pub production_id: Option<i64>,
    pub niche_id: Option<i64>,
    pub provider: Provider,
    pub capability: Capability,
    /// The pipeline step that made the call (its slug).
    pub step: String,
    pub cost: Cost,
    /// What the call would have cost at API prices when it was paid
    /// another way (the Claude subscription's `total_cost_usd`, ADR-0007).
    /// Shown as information; never counted as spending.
    pub estimate: Option<Cost>,
    /// The tokens a language model call used, when it reports them and
    /// they are not priced into `cost` (LLM Custom, at $0).
    pub tokens: Option<Tokens>,
    /// What was bought, for the Operator, e.g. `Scene 3 · still`.
    pub note: String,
}

/// A recorded charge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub charge: Charge,
    pub recorded_at: OffsetDateTime,
}

/// Records `charge` at `at` within the caller's transaction.
pub async fn record(
    conn: &mut PgConnection,
    charge: &Charge,
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO spending (production_id, niche_id, provider, capability, step, \
         cost_micros, note, recorded_at, estimate_micros, prompt_tokens, completion_tokens) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(charge.production_id)
    .bind(charge.niche_id)
    .bind(charge.provider.slug())
    .bind(charge.capability.slug())
    .bind(&charge.step)
    .bind(charge.cost.micros())
    .bind(&charge.note)
    .bind(at)
    .bind(charge.estimate.map(Cost::micros))
    .bind(
        charge
            .tokens
            .map(|tokens| i32::try_from(tokens.prompt).unwrap_or(i32::MAX)),
    )
    .bind(
        charge
            .tokens
            .map(|tokens| i32::try_from(tokens.completion).unwrap_or(i32::MAX)),
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The first instant of the calendar month (UTC) of `now`, and of the
/// month after.
pub fn month_of(now: OffsetDateTime) -> (OffsetDateTime, OffsetDateTime) {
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

/// The Monthly Spending Limit.
pub async fn monthly_limit(conn: &mut PgConnection) -> Result<Cost, sqlx::Error> {
    let micros: i64 = sqlx::query_scalar("SELECT monthly_limit_micros FROM spending_limit")
        .fetch_one(conn)
        .await?;
    Ok(Cost::from_micros(micros))
}

/// Sets the Monthly Spending Limit (more than zero) at `at`.
pub async fn set_monthly_limit(
    conn: &mut PgConnection,
    limit: Cost,
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE spending_limit SET monthly_limit_micros = $1, updated_at = $2")
        .bind(limit.micros())
        .bind(at)
        .execute(conn)
        .await?;
    Ok(())
}

/// Whether everything charged in the calendar month of `now` has reached
/// the Monthly Spending Limit. Run it in the transaction that claims work
/// which spends money, so no such work starts once the limit is reached.
pub async fn limit_reached(
    conn: &mut PgConnection,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    let (from, until) = month_of(now);
    sqlx::query_scalar(
        "SELECT COALESCE(sum(cost_micros), 0) >= (SELECT monthly_limit_micros FROM spending_limit) \
         FROM spending WHERE recorded_at >= $1 AND recorded_at < $2",
    )
    .bind(from)
    .bind(until)
    .fetch_one(conn)
    .await
}

/// Everything charged to the Production `production_id`, read on `conn`
/// (e.g. in the transaction that decides a Downgrade).
pub async fn production_total(
    conn: &mut PgConnection,
    production_id: i64,
) -> Result<Cost, sqlx::Error> {
    let micros: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(cost_micros), 0)::BIGINT FROM spending WHERE production_id = $1",
    )
    .bind(production_id)
    .fetch_one(conn)
    .await?;
    Ok(Cost::from_micros(micros))
}

/// The Downgrade decision for one Production.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Downgrade {
    /// How many planned Motion Clips, from the least important, become
    /// Animated Stills.
    pub count: usize,
    /// The estimate is within the Video Budget after them. False when even
    /// Downgrading every planned Motion Clip leaves it over.
    pub fits: bool,
}

/// Decides the Downgrade (US 65, 66): `committed` is what the Production
/// cannot get back (what it spent, plus Motion Clips that must stay), and
/// `planned` what each planned Motion Clip will cost, least important
/// first. The least important are Downgraded until the estimate fits
/// `budget`.
pub fn downgrade(budget: Cost, committed: Cost, planned: &[Cost]) -> Downgrade {
    let mut estimate = committed + planned.iter().copied().sum::<Cost>();
    let mut count = 0;
    for cost in planned {
        if estimate <= budget {
            break;
        }
        estimate = Cost::from_micros(estimate.micros() - cost.micros());
        count += 1;
    }
    Downgrade {
        count,
        fits: estimate <= budget,
    }
}

/// Reads the ledger.
#[derive(Debug, Clone)]
pub struct Ledger {
    pool: PgPool,
}

impl Ledger {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Everything charged to the Production `production_id`, oldest first.
    pub async fn production_entries(&self, production_id: i64) -> Result<Vec<Entry>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT production_id, niche_id, provider, capability, step, cost_micros, note, \
             recorded_at, estimate_micros, prompt_tokens, completion_tokens \
             FROM spending WHERE production_id = $1 ORDER BY id",
        )
        .bind(production_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(entry_from_row).collect()
    }

    /// What the calls paid another way between `from` and `until` would
    /// have cost at API prices (the sum of their estimates). Information
    /// only: it is not spending.
    pub async fn estimates_between(
        &self,
        provider: Provider,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Cost, sqlx::Error> {
        let micros: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(estimate_micros), 0)::BIGINT FROM spending \
             WHERE provider = $1 AND recorded_at >= $2 AND recorded_at < $3",
        )
        .bind(provider.slug())
        .bind(from)
        .bind(until)
        .fetch_one(&self.pool)
        .await?;
        Ok(Cost::from_micros(micros))
    }

    /// The total charged to the Production `production_id`.
    pub async fn production_total(&self, production_id: i64) -> Result<Cost, sqlx::Error> {
        let mut conn = self.pool.acquire().await?;
        production_total(&mut conn, production_id).await
    }

    /// What the Production `production_id` was charged per pipeline step
    /// (the step's slug), for each step that recorded a charge, in the
    /// order the steps were first charged.
    pub async fn production_totals_by_step(
        &self,
        production_id: i64,
    ) -> Result<Vec<(String, Cost)>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT step, sum(cost_micros)::BIGINT AS micros FROM spending \
             WHERE production_id = $1 GROUP BY step ORDER BY min(id)",
        )
        .bind(production_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok((
                    row.try_get("step")?,
                    Cost::from_micros(row.try_get("micros")?),
                ))
            })
            .collect()
    }

    /// The total charged in `[from, until)`, across all Niches.
    pub async fn total_between(
        &self,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Cost, sqlx::Error> {
        let micros: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(cost_micros), 0)::BIGINT FROM spending \
             WHERE recorded_at >= $1 AND recorded_at < $2",
        )
        .bind(from)
        .bind(until)
        .fetch_one(&self.pool)
        .await?;
        Ok(Cost::from_micros(micros))
    }
}

/// What one Niche was charged in a time range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NicheTotal {
    pub niche_id: i64,
    pub cost: Cost,
    /// Productions of the Niche that were charged more than nothing.
    pub productions: u32,
}

impl Ledger {
    /// What each Niche was charged in `[from, until)`, most first; Niches
    /// charged nothing are left out.
    pub async fn totals_by_niche(
        &self,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Vec<NicheTotal>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT niche_id, sum(cost_micros)::BIGINT AS micros, \
             count(DISTINCT production_id) FILTER (WHERE cost_micros > 0) AS productions \
             FROM spending WHERE recorded_at >= $1 AND recorded_at < $2 \
             AND niche_id IS NOT NULL GROUP BY niche_id HAVING sum(cost_micros) > 0 \
             ORDER BY micros DESC, niche_id",
        )
        .bind(from)
        .bind(until)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let productions: i64 = row.try_get("productions")?;
                Ok(NicheTotal {
                    niche_id: row.try_get("niche_id")?,
                    cost: Cost::from_micros(row.try_get("micros")?),
                    productions: u32::try_from(productions).unwrap_or(u32::MAX),
                })
            })
            .collect()
    }

    /// What each provider was charged in `[from, until)`: every provider,
    /// most first (ties in [`Provider::ALL`] order).
    pub async fn totals_by_provider(
        &self,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Vec<(Provider, Cost)>, sqlx::Error> {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT provider, sum(cost_micros)::BIGINT FROM spending \
             WHERE recorded_at >= $1 AND recorded_at < $2 GROUP BY provider",
        )
        .bind(from)
        .bind(until)
        .fetch_all(&self.pool)
        .await?;
        let mut totals: Vec<(Provider, Cost)> = Provider::ALL
            .into_iter()
            .map(|provider| {
                let micros = rows
                    .iter()
                    .find(|(slug, _)| slug == provider.slug())
                    .map_or(0, |(_, micros)| *micros);
                (provider, Cost::from_micros(micros))
            })
            .collect();
        totals.sort_by_key(|(_, cost)| std::cmp::Reverse(cost.micros()));
        Ok(totals)
    }

    /// What each Production was charged in `[from, until)`, most first, at
    /// most `limit` of them; Productions charged nothing are left out.
    pub async fn totals_by_production(
        &self,
        from: OffsetDateTime,
        until: OffsetDateTime,
        limit: u32,
    ) -> Result<Vec<(i64, Cost)>, sqlx::Error> {
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT production_id, sum(cost_micros)::BIGINT AS micros FROM spending \
             WHERE recorded_at >= $1 AND recorded_at < $2 AND production_id IS NOT NULL \
             GROUP BY production_id HAVING sum(cost_micros) > 0 \
             ORDER BY micros DESC, production_id DESC LIMIT $3",
        )
        .bind(from)
        .bind(until)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, micros)| (id, Cost::from_micros(micros)))
            .collect())
    }
}

fn entry_from_row(row: &sqlx::postgres::PgRow) -> Result<Entry, sqlx::Error> {
    let decode = |column: &str, message: String| sqlx::Error::ColumnDecode {
        index: column.to_owned(),
        source: message.into(),
    };
    let provider: String = row.try_get("provider")?;
    let capability: String = row.try_get("capability")?;
    Ok(Entry {
        charge: Charge {
            production_id: row.try_get("production_id")?,
            niche_id: row.try_get("niche_id")?,
            provider: Provider::from_slug(&provider)
                .ok_or_else(|| decode("provider", format!("unknown provider {provider:?}")))?,
            capability: Capability::from_slug(&capability).ok_or_else(|| {
                decode("capability", format!("unknown capability {capability:?}"))
            })?,
            step: row.try_get("step")?,
            cost: Cost::from_micros(row.try_get("cost_micros")?),
            estimate: row
                .try_get::<Option<i64>, _>("estimate_micros")?
                .map(Cost::from_micros),
            tokens: tokens_of(row)?,
            note: row.try_get("note")?,
        },
        recorded_at: row.try_get("recorded_at")?,
    })
}

/// The tokens of a spending row, when it has them.
fn tokens_of(row: &sqlx::postgres::PgRow) -> Result<Option<Tokens>, sqlx::Error> {
    let count = |column: &str| -> Result<Option<u32>, sqlx::Error> {
        Ok(row
            .try_get::<Option<i32>, _>(column)?
            .map(|tokens| u32::try_from(tokens).unwrap_or(0)))
    };
    Ok(
        match (count("prompt_tokens")?, count("completion_tokens")?) {
            (None, None) => None,
            (prompt, completion) => Some(Tokens {
                prompt: prompt.unwrap_or(0),
                completion: completion.unwrap_or(0),
            }),
        },
    )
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

#[cfg(test)]
mod downgrade_tests {
    use super::{Downgrade, downgrade};
    use providers::Cost;

    fn cents(values: &[i64]) -> Vec<Cost> {
        values.iter().copied().map(Cost::from_cents).collect()
    }

    #[test]
    fn the_least_important_motion_clips_go_until_the_estimate_fits() {
        let budget = Cost::from_cents(250);
        let committed = Cost::from_cents(16);
        assert_eq!(
            downgrade(budget, committed, &cents(&[100, 100, 100, 100])),
            Downgrade {
                count: 2,
                fits: true
            }
        );
        assert_eq!(
            downgrade(budget, committed, &cents(&[10, 10])),
            Downgrade {
                count: 0,
                fits: true
            }
        );
    }

    #[test]
    fn spending_over_the_budget_cannot_be_downgraded_away() {
        assert_eq!(
            downgrade(Cost::from_cents(100), Cost::from_cents(120), &cents(&[50])),
            Downgrade {
                count: 1,
                fits: false
            }
        );
    }
}
