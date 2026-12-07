//! Settings → Claude & LLM (US 6–10, ADR-0007): which backend every Claude
//! job uses, the subscription tokens, and their status: valid, or the usage
//! limit reached until a reset time.
//!
//! It also holds the language model per task (spec #64, US 14–21,
//! ADR-0008): Penulisan and Quality Check each go to Claude or to the active
//! LLM Custom account. Both default to Claude; Riset always uses Claude.
//!
//! Tokens are Provider Accounts of [`Provider::ClaudeSubscription`] (spec
//! #54, US 7–8): added, tested (with a minimal `claude -p` call), activated,
//! replaced and deleted through the account commands in `api_keys`. The
//! active one is the token every `claude -p` gets. The pipeline records a
//! usage limit on the active account when a Production pauses for it
//! (`pipeline::pause_for_claude_limit`); activating another account resumes
//! those Productions right away.

use std::collections::HashMap;

use providers::claude::ClaudeBackend;
use providers::language_models::{LanguageModel, LanguageTask};
use providers::openai_compat::VisionCheck;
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
    /// Who does each task: Penulisan (Story writing, Story check and fit,
    /// Publish Kit) and the Quality Check of Scene visuals; read with
    /// [`ClaudeSettings::language_model`].
    language_models: HashMap<LanguageTask, LanguageModel>,
    /// The active LLM Custom account (its name and model); `None` when none
    /// is saved, so no task can move to LLM Custom.
    pub custom_llm: Option<ProviderAccount>,
}

impl ClaudeSettings {
    /// The language model `task` goes to.
    pub fn language_model(&self, task: LanguageTask) -> LanguageModel {
        self.language_models.get(&task).copied().unwrap_or_default()
    }
}

/// Why a task stayed on its language model.
#[derive(Debug, thiserror::Error)]
pub enum LanguageModelError {
    /// LLM Custom needs a saved account (Pengaturan → API Keys).
    #[error("no LLM Custom account is saved")]
    NoCustomLlmAccount,
    /// Quality Check stays on Claude: the active LLM Custom account
    /// `label`'s `model` failed the image test, and `reason` is what its
    /// server said (spec #64, US 15).
    #[error("LLM Custom {label:?} ({model}) failed the image test: {reason}")]
    CannotReadImages {
        label: String,
        model: String,
        reason: String,
    },
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for LanguageModelError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// The `claude_settings` column that holds `task`'s choice (the names
/// predate the tasks' own: `writer_model` is Penulisan's).
fn column(task: LanguageTask) -> &'static str {
    match task {
        LanguageTask::Writing => "writer_model",
        LanguageTask::Quality => "quality_model",
    }
}

/// The language model a stored slug names.
fn model_of(slug: &str) -> Result<LanguageModel, Error> {
    LanguageModel::from_slug(slug)
        .ok_or_else(|| Error::Internal(format!("unknown language model {slug:?}")))
}

/// Whether a task uses LLM Custom now. Callers hold the LLM Custom
/// accounts' lock (`api_keys::lock_provider`), as
/// [`Studio::set_language_model`] does, so deleting the last account and
/// moving a task to LLM Custom can't cross.
pub(crate) async fn custom_llm_in_use(conn: &mut PgConnection) -> Result<bool, sqlx::Error> {
    let any_task = LanguageTask::ALL
        .map(|task| format!("{} = $1", column(task)))
        .join(" OR ");
    sqlx::query_scalar(&format!("SELECT {any_task} FROM claude_settings"))
        .bind(LanguageModel::CustomLlm.slug())
        .fetch_one(conn)
        .await
}

/// One saved Claude subscription token: a Provider Account of
/// [`Provider::ClaudeSubscription`], with what only tokens have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeAccount {
    pub account: ProviderAccount,
    pub status: ClaudeTokenStatus,
    /// When a `claude setup-token` token stops working: a year after it
    /// was added (the CLI doesn't say which plan, or when exactly).
    pub expires_at: OffsetDateTime,
}

/// A year after `added`, when a `claude setup-token` token stops working.
fn token_expiry(added: OffsetDateTime) -> OffsetDateTime {
    added
        .replace_year(added.year() + 1)
        .unwrap_or(added + time::Duration::days(365))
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

/// Records that the usage limit of subscription account `account` (the
/// active one when `None`) is reached until `until`, and returns that
/// account's name.
pub(crate) async fn record_limit(
    conn: &mut PgConnection,
    until: OffsetDateTime,
    account: Option<ProviderAccountId>,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE provider_accounts SET usage_limit_until = $1 \
         WHERE provider = $2 AND CASE WHEN $3::bigint IS NULL THEN active ELSE id = $3 END \
         RETURNING label",
    )
    .bind(until)
    .bind(Provider::ClaudeSubscription.slug())
    .bind(account.map(ProviderAccountId::get))
    .fetch_optional(conn)
    .await
}

/// The name of the active subscription account when it is not at its
/// usage limit at `now`.
pub(crate) async fn usable_account(
    conn: &mut PgConnection,
    now: OffsetDateTime,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT label FROM provider_accounts WHERE provider = $1 AND active \
         AND (usage_limit_until IS NULL OR usage_limit_until <= $2)",
    )
    .bind(Provider::ClaudeSubscription.slug())
    .bind(now)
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
                expires_at: token_expiry(account.created_at),
                account,
            })
            .collect();
        let active = accounts.iter().find(|claude| claude.account.active);
        let (from, until) = ledger::month_of(now);
        let estimate_this_month = ledger::Ledger::new(self.pool.clone())
            .estimates_between(Provider::ClaudeSubscription, from, until)
            .await?;
        let custom_llm = self
            .provider_accounts(Provider::CustomLlm)
            .await?
            .into_iter()
            .find(|account| account.active);
        let mut language_models = HashMap::new();
        for task in LanguageTask::ALL {
            language_models.insert(task, self.language_model(task).await?);
        }
        Ok(ClaudeSettings {
            language_models,
            custom_llm,
            backend,
            account: active.map(|claude| claude.account.label.clone()),
            token: active.and_then(|claude| claude.account.masked.clone()),
            status: active.map_or(ClaudeTokenStatus::Missing, |claude| claude.status.clone()),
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

    /// The language model the Operator chose for `task`, read when a step
    /// runs.
    pub(crate) async fn language_model(&self, task: LanguageTask) -> Result<LanguageModel, Error> {
        let slug: String =
            sqlx::query_scalar(&format!("SELECT {} FROM claude_settings", column(task)))
                .fetch_one(&self.pool)
                .await?;
        model_of(&slug)
    }

    /// Gives `task` to `model` from the next step on. LLM Custom needs a
    /// saved account, and for Quality Check its model must first read a
    /// small test image (US 15); nothing switches back automatically.
    pub async fn set_language_model(
        &self,
        task: LanguageTask,
        model: LanguageModel,
    ) -> Result<(), LanguageModelError> {
        if (task, model) == (LanguageTask::Quality, LanguageModel::CustomLlm) {
            self.test_vision().await?;
        }
        let mut tx = self.pool.begin().await?;
        crate::api_keys::lock_provider(&mut tx, Provider::CustomLlm).await?;
        if model == LanguageModel::CustomLlm {
            let accounts: i64 =
                sqlx::query_scalar("SELECT count(*) FROM provider_accounts WHERE provider = $1")
                    .bind(Provider::CustomLlm.slug())
                    .fetch_one(&mut *tx)
                    .await?;
            if accounts == 0 {
                return Err(LanguageModelError::NoCustomLlmAccount);
            }
        }
        sqlx::query(&format!(
            "UPDATE claude_settings SET {} = $1, updated_at = $2",
            column(task)
        ))
        .bind(model.slug())
        .bind(self.clock.now())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::info!(
            task = task.name(),
            model = model.slug(),
            "language model chosen"
        );
        Ok(())
    }

    /// Tests the active LLM Custom account with an image before Quality
    /// Check moves to it. Runs before the choice is written, without
    /// holding a lock, since a model on the Operator's own server may take
    /// a while.
    async fn test_vision(&self) -> Result<(), LanguageModelError> {
        let account = self
            .active_custom_llm()
            .await?
            .ok_or(LanguageModelError::NoCustomLlmAccount)?;
        match self.key_validator.check_vision(&account.endpoint).await {
            VisionCheck::Valid => Ok(()),
            VisionCheck::Failed { reason } => {
                tracing::info!(
                    account = account.id.get(),
                    model = account.endpoint.model(),
                    %reason,
                    "LLM Custom failed the image test; Quality Check stays on Claude"
                );
                Err(LanguageModelError::CannotReadImages {
                    label: account.label,
                    model: account.endpoint.model().to_owned(),
                    reason,
                })
            }
        }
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
