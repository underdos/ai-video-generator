//! The spending ledger: the cost of every provider call, recorded against
//! the Production (and Niche) it was made for.
//!
//! [`record`] runs inside the caller's transaction, so a charge commits
//! together with what was bought (an asset, a Story) and a resumed
//! Production never pays twice for finished work. Queries add charges up per
//! Production, per capability, and per time range (a calendar month for the
//! Monthly Spending Limit).
//!
//! Extension points: the Video Budget estimate, the Downgrade decision, and
//! the Monthly Spending Limit check belong here, as functions over these
//! totals (the limit check runs in the job-claim transaction, ADR-0003).

use db::PgPool;
use providers::{Capability, Cost, Provider};
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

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
         cost_micros, note, recorded_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(charge.production_id)
    .bind(charge.niche_id)
    .bind(charge.provider.slug())
    .bind(charge.capability.slug())
    .bind(&charge.step)
    .bind(charge.cost.micros())
    .bind(&charge.note)
    .bind(at)
    .execute(conn)
    .await?;
    Ok(())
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
             recorded_at FROM spending WHERE production_id = $1 ORDER BY id",
        )
        .bind(production_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(entry_from_row).collect()
    }

    /// The total charged to the Production `production_id`.
    pub async fn production_total(&self, production_id: i64) -> Result<Cost, sqlx::Error> {
        let micros: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(cost_micros), 0)::BIGINT FROM spending WHERE production_id = $1",
        )
        .bind(production_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Cost::from_micros(micros))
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
            note: row.try_get("note")?,
        },
        recorded_at: row.try_get("recorded_at")?,
    })
}
