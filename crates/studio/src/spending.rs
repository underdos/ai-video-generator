//! Spending and the Monthly Spending Limit (S4-04, S4-05, US 68, 69): what
//! the month, each Niche, each provider, and each Production spent, read
//! from the ledger; and the global limit that halts all production when the
//! month's spending reaches it.
//!
//! Halting happens in the worker: while the limit is reached, jobs that
//! spend money (every step of a real Production; Dry Runs spend nothing)
//! are not claimed, a check made in the claim transaction (ADR-0003). A
//! running Production therefore pauses after its last finished step and
//! resumes by itself in the next month or once the limit is raised.

use ledger::{Ledger, month_of};
use sqlx::Row;
use time::OffsetDateTime;

use crate::{
    Cost, Error, NicheId, ProductionId, ProductionStatus, Provider, StepState, Studio, Usd,
};

/// How many Productions the spending page lists.
pub const TOP_PRODUCTIONS: u32 = 10;

/// The share of the limit at which the spending meter warns.
pub const SPENDING_WARNING_PERCENT: u32 = 80;

/// The current calendar month's spending against the Monthly Spending
/// Limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthlySpending {
    /// The first instant of the month (UTC).
    pub month: OffsetDateTime,
    /// The first instant of the next month, when spending starts again
    /// from zero.
    pub next_month: OffsetDateTime,
    /// Everything charged this month.
    pub spent: Cost,
    /// The Monthly Spending Limit.
    pub limit: Usd,
    /// Whether `spent` has reached `limit`: production is halted.
    pub reached: bool,
    /// What the month will have cost at this month's rate so far.
    pub projected: Cost,
}

impl MonthlySpending {
    /// `spent` as a share of `limit`, in percent (may exceed 100).
    pub fn percent(&self) -> u32 {
        let limit = Cost::from_cents(self.limit.cents()).micros();
        if limit <= 0 {
            return 100;
        }
        u32::try_from(self.spent.micros().saturating_mul(100) / limit).unwrap_or(u32::MAX)
    }

    /// The spending at which the meter warns: [`SPENDING_WARNING_PERCENT`]
    /// of the limit.
    pub fn warning_at(&self) -> Usd {
        Usd::from_cents(self.limit.cents() * i64::from(SPENDING_WARNING_PERCENT) / 100)
    }
}

/// What one Niche spent this month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheSpending {
    pub niche: NicheId,
    pub name: String,
    pub spent: Cost,
    /// Its Productions that spent anything this month.
    pub productions: u32,
}

/// What one Production spent this month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionSpending {
    pub id: ProductionId,
    pub idea: String,
    pub niche_name: String,
    pub video_budget: Usd,
    pub spent: Cost,
    /// How many of its Scenes the Video Budget Downgraded.
    pub downgraded: u32,
}

/// The spending page: the month, and what each Niche, provider, and
/// Production spent in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendingReport {
    pub month: MonthlySpending,
    /// Niches that spent anything, most first.
    pub per_niche: Vec<NicheSpending>,
    /// Every provider, most first.
    pub per_provider: Vec<(Provider, Cost)>,
    /// The [`TOP_PRODUCTIONS`] Productions that spent the most.
    pub top_productions: Vec<ProductionSpending>,
}

/// Why the Monthly Spending Limit was not changed.
#[derive(Debug, thiserror::Error)]
pub enum SetSpendingLimitError {
    #[error("the Monthly Spending Limit must be more than $0")]
    NotPositive,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for SetSpendingLimitError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// Whether a Production with these facts is paused by the Monthly Spending
/// Limit: a real Production that would run, while the limit is reached,
/// once its current step is no longer running.
pub(crate) fn paused_by_limit(
    reached: bool,
    dry_run: bool,
    status: ProductionStatus,
    step_state: StepState,
) -> bool {
    reached
        && !dry_run
        && matches!(status, ProductionStatus::Running | ProductionStatus::Queued)
        && step_state != StepState::Running
}

impl Studio {
    /// Sets the Monthly Spending Limit. Raising it above the month's
    /// spending lets paused Productions run on.
    pub async fn set_monthly_spending_limit(
        &self,
        limit: Usd,
    ) -> Result<(), SetSpendingLimitError> {
        if limit.cents() <= 0 {
            return Err(SetSpendingLimitError::NotPositive);
        }
        let mut conn = self.pool.acquire().await?;
        ledger::set_monthly_limit(&mut conn, Cost::from_cents(limit.cents()), self.clock.now())
            .await?;
        Ok(())
    }

    /// The current month's spending against the Monthly Spending Limit.
    /// Schedules check `reached` and skip while it is true.
    pub async fn monthly_spending(&self) -> Result<MonthlySpending, Error> {
        let now = self.clock.now();
        let (month, next_month) = month_of(now);
        let mut conn = self.pool.acquire().await?;
        let limit = ledger::monthly_limit(&mut conn).await?;
        drop(conn);
        let spent = Ledger::new(self.pool.clone())
            .total_between(month, next_month)
            .await?;
        // A rate from less than a day of spending says little.
        let elapsed = (now - month).whole_seconds().max(86_400);
        let length = (next_month - month).whole_seconds();
        let projected = i128::from(spent.micros()) * i128::from(length) / i128::from(elapsed);
        Ok(MonthlySpending {
            month,
            next_month,
            spent,
            limit: Usd::from_cents(limit.cents_rounded()),
            reached: spent >= limit,
            projected: Cost::from_micros(i64::try_from(projected).unwrap_or(i64::MAX)),
        })
    }

    /// Whether the month's spending has reached the Monthly Spending Limit.
    pub(crate) async fn spending_halted(&self) -> Result<bool, Error> {
        let mut conn = self.pool.acquire().await?;
        Ok(ledger::limit_reached(&mut conn, self.clock.now()).await?)
    }

    /// The spending page.
    pub async fn spending_report(&self) -> Result<SpendingReport, Error> {
        let month = self.monthly_spending().await?;
        let ledger = Ledger::new(self.pool.clone());
        let (from, until) = (month.month, month.next_month);

        let niche_totals = ledger.totals_by_niche(from, until).await?;
        let names: Vec<(i64, String)> =
            sqlx::query_as("SELECT id, name FROM niches WHERE id = ANY($1)")
                .bind(
                    niche_totals
                        .iter()
                        .map(|total| total.niche_id)
                        .collect::<Vec<_>>(),
                )
                .fetch_all(&self.pool)
                .await?;
        let per_niche = niche_totals
            .into_iter()
            .map(|total| NicheSpending {
                niche: NicheId::from(total.niche_id),
                name: names
                    .iter()
                    .find(|(id, _)| *id == total.niche_id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_default(),
                spent: total.cost,
                productions: total.productions,
            })
            .collect();

        let production_totals = ledger
            .totals_by_production(from, until, TOP_PRODUCTIONS)
            .await?;
        let rows = sqlx::query(
            "SELECT p.id, COALESCE(i.text, '') AS idea, n.name AS niche_name, \
             p.video_budget_cents, (SELECT count(*) FROM scenes s \
             WHERE s.production_id = p.id AND s.downgraded)::INT AS downgraded \
             FROM productions p JOIN niches n ON n.id = p.niche_id \
             LEFT JOIN ideas i ON i.id = p.idea_id WHERE p.id = ANY($1)",
        )
        .bind(
            production_totals
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
        )
        .fetch_all(&self.pool)
        .await?;
        let mut top_productions = Vec::with_capacity(production_totals.len());
        for (id, spent) in production_totals {
            let Some(row) = rows
                .iter()
                .find(|row| row.try_get::<i64, _>("id").ok() == Some(id))
            else {
                continue;
            };
            top_productions.push(ProductionSpending {
                id: ProductionId::from(id),
                idea: row.try_get("idea")?,
                niche_name: row.try_get("niche_name")?,
                video_budget: Usd::from_cents(row.try_get("video_budget_cents")?),
                spent,
                downgraded: u32::try_from(row.try_get::<i32, _>("downgraded")?).unwrap_or(0),
            });
        }

        Ok(SpendingReport {
            per_provider: ledger.totals_by_provider(from, until).await?,
            month,
            per_niche,
            top_productions,
        })
    }
}
