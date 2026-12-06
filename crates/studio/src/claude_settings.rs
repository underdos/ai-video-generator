//! Settings → Claude (US 6–10, ADR-0007): which backend every Claude job
//! uses, the subscription token (tested on save with a minimal `claude -p`
//! call, stored encrypted under ADR-0005, shown masked), and its status:
//! valid, or the usage limit reached until a reset time.
//!
//! The pipeline records the limit here when a Production pauses for it
//! (`pipeline::pause_for_claude_limit`).

use providers::claude::{ClaudeBackend, TokenCheck};
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use crate::api_keys::mask;
use crate::{Cost, Error, Provider, SCHEDULE_OFFSET, Studio};

/// What Settings → Claude shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeSettings {
    pub backend: ClaudeBackend,
    /// The saved subscription token, masked (`••••••••` and its last four
    /// characters); `None` when none is saved.
    pub token: Option<String>,
    pub status: ClaudeTokenStatus,
    /// What this month's (UTC) subscription calls would have cost at API
    /// prices, by the CLI's estimates. Information only.
    pub estimate_this_month: Cost,
}

/// Where the saved subscription token stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeTokenStatus {
    /// No token saved (or one the master key cannot read).
    Missing,
    /// Claude answered with it at `checked_at`.
    Valid { checked_at: OffsetDateTime },
    /// The subscription's usage limit is reached until `until`.
    LimitReached { until: OffsetDateTime },
}

/// Why a subscription token was not saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveClaudeTokenError {
    #[error("the token is empty")]
    Empty,
    #[error("Claude rejected the token: {reason}")]
    Rejected { reason: String },
    #[error("the token could not be checked: {reason}")]
    Unavailable { reason: String },
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for SaveClaudeTokenError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// `15:45`: `at` as a WIB clock time, as the Operator reads reset times.
pub fn wib_clock(at: OffsetDateTime) -> String {
    let local = at.to_offset(SCHEDULE_OFFSET);
    format!("{:02}:{:02}", local.hour(), local.minute())
}

/// Records that the subscription's usage limit is reached until `until`.
pub(crate) async fn record_limit(
    conn: &mut PgConnection,
    until: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE claude_settings SET limit_until = $1, updated_at = $2")
        .bind(until)
        .bind(now)
        .execute(conn)
        .await?;
    Ok(())
}

impl Studio {
    /// What Settings → Claude shows.
    pub async fn claude_settings(&self) -> Result<ClaudeSettings, Error> {
        let row = sqlx::query("SELECT backend, token_checked_at, limit_until FROM claude_settings")
            .fetch_one(&self.pool)
            .await?;
        let backend: String = row.try_get("backend")?;
        let backend = ClaudeBackend::from_slug(&backend)
            .ok_or_else(|| Error::Internal(format!("unknown Claude backend {backend:?}")))?;
        let checked_at: Option<OffsetDateTime> = row.try_get("token_checked_at")?;
        let limit_until: Option<OffsetDateTime> = row.try_get("limit_until")?;
        let token = self.api_key(Provider::ClaudeSubscription).await?;
        let now = self.clock.now();
        let status = match (&token, limit_until, checked_at) {
            (None, _, _) => ClaudeTokenStatus::Missing,
            (Some(_), Some(until), _) if until > now => ClaudeTokenStatus::LimitReached { until },
            (Some(_), _, checked_at) => ClaudeTokenStatus::Valid {
                checked_at: checked_at.unwrap_or(now),
            },
        };
        let (from, until) = ledger::month_of(now);
        let estimate_this_month = ledger::Ledger::new(self.pool.clone())
            .estimates_between(Provider::ClaudeSubscription, from, until)
            .await?;
        Ok(ClaudeSettings {
            backend,
            token: token.map(|token| mask(token.expose())),
            status,
            estimate_this_month,
        })
    }

    /// The backend every Claude job uses.
    pub(crate) async fn claude_backend(&self) -> Result<ClaudeBackend, Error> {
        let backend: String = sqlx::query_scalar("SELECT backend FROM claude_settings")
            .fetch_one(&self.pool)
            .await?;
        ClaudeBackend::from_slug(&backend)
            .ok_or_else(|| Error::Internal(format!("unknown Claude backend {backend:?}")))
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

    /// Tests `token` (from `claude setup-token`) with a minimal CLI call
    /// and, if Claude takes it, saves it encrypted, replacing any previous
    /// one. A token whose subscription is at its usage limit works, so it
    /// is saved with the limit's reset time. A refused token leaves the
    /// old one in place.
    pub async fn save_claude_token(
        &self,
        token: &str,
    ) -> Result<ClaudeSettings, SaveClaudeTokenError> {
        let token = token.trim();
        if token.is_empty() {
            return Err(SaveClaudeTokenError::Empty);
        }
        if self.master_key.is_none() {
            return Err(Error::Internal("no master key configured".into()).into());
        }
        let limit_until = match self.claude_token_checker.check_token(token).await {
            TokenCheck::Valid => None,
            TokenCheck::LimitReached { resets_at } => Some(resets_at),
            TokenCheck::Rejected { reason } => {
                tracing::info!(%reason, "Claude subscription token rejected");
                return Err(SaveClaudeTokenError::Rejected { reason });
            }
            TokenCheck::Unavailable { reason } => {
                tracing::warn!(%reason, "Claude subscription token not checked");
                return Err(SaveClaudeTokenError::Unavailable { reason });
            }
        };
        self.store_key(Provider::ClaudeSubscription, token, None, None)
            .await?;
        let now = self.clock.now();
        sqlx::query(
            "UPDATE claude_settings SET token_checked_at = $1, limit_until = $2, updated_at = $1",
        )
        .bind(now)
        .bind(limit_until)
        .execute(&self.pool)
        .await?;
        Ok(self.claude_settings().await?)
    }
}
