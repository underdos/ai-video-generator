//! Settings → Claude (US 6–10, ADR-0007): which backend every Claude job
//! uses, the subscription tokens, and their status: valid, or the usage
//! limit reached until a reset time.
//!
//! Tokens are Provider Accounts of [`Provider::ClaudeSubscription`] (spec
//! #54, US 7–8): added, tested (with a minimal `claude -p` call), activated,
//! replaced and deleted through the account commands in `api_keys`. The
//! active one is the token every `claude -p` gets. The pipeline records a
//! usage limit on the active account when a Production pauses for it
//! (`pipeline::pause_for_claude_limit`); activating another account resumes
//! those Productions right away.

use providers::claude::ClaudeBackend;
use sqlx::PgConnection;
use time::OffsetDateTime;

use crate::api_keys::{ProviderAccount, ProviderAccountId};
use crate::{Cost, Error, Provider, SCHEDULE_OFFSET, Studio};

/// What Settings → Claude shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeSettings {
    pub backend: ClaudeBackend,
    /// The active subscription account's name, e.g. `Pribadi`; `None` when
    /// no token is saved.
    pub account: Option<String>,
    /// The active account's token, masked (`••••••••` and its last four
    /// characters); `None` when none is saved.
    pub token: Option<String>,
    /// The active account's status: the one every Claude job runs into.
    pub status: ClaudeTokenStatus,
    /// Every saved subscription token (spec #54, US 7), oldest first.
    pub accounts: Vec<ClaudeAccount>,
    /// What this month's (UTC) subscription calls would have cost at API
    /// prices, by the CLI's estimates. Information only.
    pub estimate_this_month: Cost,
}

/// One saved Claude subscription token: a Provider Account of
/// [`Provider::ClaudeSubscription`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeAccount {
    pub id: ProviderAccountId,
    pub label: String,
    /// Every Claude job on the subscription uses this token.
    pub active: bool,
    /// `••••••••` and the token's last four characters; `None` when the
    /// master key cannot read it.
    pub masked: Option<String>,
    pub status: ClaudeTokenStatus,
    pub created_at: OffsetDateTime,
}

/// Where a saved subscription token stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeTokenStatus {
    /// No token saved (or one the master key cannot read).
    Missing,
    /// Claude answered with it at `checked_at`.
    Valid { checked_at: OffsetDateTime },
    /// The subscription's usage limit is reached until `until`.
    LimitReached { until: OffsetDateTime },
}

impl ClaudeTokenStatus {
    fn of(account: &ProviderAccount, now: OffsetDateTime) -> Self {
        match (&account.masked, account.usage_limit_until) {
            (None, _) => Self::Missing,
            (Some(_), Some(until)) if until > now => Self::LimitReached { until },
            (Some(_), _) => Self::Valid {
                checked_at: account.checked_at,
            },
        }
    }
}

/// `15:45`: `at` as a WIB clock time, as the Operator reads reset times.
pub fn wib_clock(at: OffsetDateTime) -> String {
    let local = at.to_offset(SCHEDULE_OFFSET);
    format!("{:02}:{:02}", local.hour(), local.minute())
}

/// Records that the active subscription account's usage limit is reached
/// until `until`, and returns that account's name.
pub(crate) async fn record_limit(
    conn: &mut PgConnection,
    until: OffsetDateTime,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE provider_accounts SET usage_limit_until = $1 \
         WHERE provider = 'claude_subscription' AND active RETURNING label",
    )
    .bind(until)
    .fetch_optional(conn)
    .await
}

/// The backend a stored slug names.
fn backend_of(slug: String) -> Result<ClaudeBackend, Error> {
    ClaudeBackend::from_slug(&slug)
        .ok_or_else(|| Error::Internal(format!("unknown Claude backend {slug:?}")))
}

impl Studio {
    /// What Settings → Claude shows.
    pub async fn claude_settings(&self) -> Result<ClaudeSettings, Error> {
        let backend = self.claude_backend().await?;
        let now = self.clock.now();
        let accounts: Vec<ClaudeAccount> = self
            .provider_accounts(Provider::ClaudeSubscription)
            .await?
            .into_iter()
            .map(|account| ClaudeAccount {
                status: ClaudeTokenStatus::of(&account, now),
                id: account.id,
                label: account.label,
                active: account.active,
                masked: account.masked,
                created_at: account.created_at,
            })
            .collect();
        let active = accounts.iter().find(|account| account.active);
        let (from, until) = ledger::month_of(now);
        let estimate_this_month = ledger::Ledger::new(self.pool.clone())
            .estimates_between(Provider::ClaudeSubscription, from, until)
            .await?;
        Ok(ClaudeSettings {
            backend,
            account: active.map(|account| account.label.clone()),
            token: active.and_then(|account| account.masked.clone()),
            status: active.map_or(ClaudeTokenStatus::Missing, |account| account.status.clone()),
            accounts,
            estimate_this_month,
        })
    }

    /// The backend every Claude job uses.
    pub(crate) async fn claude_backend(&self) -> Result<ClaudeBackend, Error> {
        backend_of(
            sqlx::query_scalar("SELECT backend FROM claude_settings")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Sends every Claude job to `backend` from now on. Never switched
    /// automatically (no fallback from the subscription to the API key).
    pub async fn set_claude_backend(&self, backend: ClaudeBackend) -> Result<(), Error> {
        sqlx::query("UPDATE claude_settings SET backend = $1, updated_at = $2")
            .bind(backend.slug())
            .bind(self.clock.now())
            .execute(&self.pool)
            .await?;
        tracing::info!(backend = backend.slug(), "Claude backend chosen");
        Ok(())
    }

    /// `account` of the Claude subscription just became the active, usable
    /// one (activated, or its token replaced): unless it is at its own
    /// usage limit, Productions waiting on the limit go on now with it
    /// (spec #54, US 8) instead of at the reset time.
    pub(crate) async fn claude_account_ready(
        &self,
        account: &ProviderAccount,
    ) -> Result<(), Error> {
        let now = self.clock.now();
        if account.usage_limit_until.is_some_and(|until| until > now) {
            return Ok(());
        }
        let resumed = crate::pipeline::resume_claude_waits(&self.pool, &account.label, now).await?;
        if resumed > 0 {
            tracing::info!(
                account = account.id.get(),
                productions = resumed,
                "Claude account activated; Productions waiting on the usage limit resumed"
            );
        }
        Ok(())
    }
}
