//! Settings → Claude from the browser (S6-02, S7-02; spec #41 US 6–10,
//! spec #54 US 7–8): the backend choice, the subscription tokens and their
//! status. Tokens are Provider Accounts of `KeyProvider::ClaudeSubscription`,
//! added, activated, replaced and deleted with the account server functions
//! in `api_keys`. Studio tests, encrypts, and masks the tokens; this module
//! only translates. The browser never receives a saved token, only its mask.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

/// The Claude tab of Pengaturan.
pub const CLAUDE_SETTINGS_PATH: &str = "/pengaturan/claude";

/// How Claude is reached; mirrors `studio::ClaudeBackend`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendChoice {
    /// The Operator's subscription, through the Claude Code CLI.
    Subscription,
    /// The Anthropic API key (Pengaturan · API Keys).
    ApiKey,
}

#[cfg(feature = "ssr")]
impl From<studio::ClaudeBackend> for BackendChoice {
    fn from(backend: studio::ClaudeBackend) -> Self {
        match backend {
            studio::ClaudeBackend::Subscription => BackendChoice::Subscription,
            studio::ClaudeBackend::ApiKey => BackendChoice::ApiKey,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<BackendChoice> for studio::ClaudeBackend {
    fn from(choice: BackendChoice) -> Self {
        match choice {
            BackendChoice::Subscription => studio::ClaudeBackend::Subscription,
            BackendChoice::ApiKey => studio::ClaudeBackend::ApiKey,
        }
    }
}

/// Where the saved token stands, for its badge and alert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenStatusView {
    Missing,
    /// Claude answered with it on `checked` (e.g. `6 Des 2026`).
    Valid {
        checked: String,
    },
    /// The usage limit is reached; it resets at `at` (WIB, `15:45`).
    LimitReached {
        at: String,
    },
}

/// One saved subscription token (a Provider Account), as its row shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeAccountView {
    pub id: i64,
    /// The Operator's name for it, e.g. `Pribadi`.
    pub label: String,
    /// Every Claude job on the subscription uses it.
    pub active: bool,
    /// `••••••••` and the token's last four characters; `None` when the
    /// server cannot read it (it must be replaced).
    pub masked: Option<String>,
    pub status: TokenStatusView,
    /// When it was added and, a year on, when a `claude setup-token` token
    /// stops working: `6 Des 2026`, `6 Des 2027`.
    pub added: String,
    pub expires: String,
}

/// What the tab shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeSettingsView {
    pub backend: BackendChoice,
    /// The active account's name; `None` until a token is saved.
    pub account: Option<String>,
    /// The active account's token, masked; `None` until one is saved.
    pub token: Option<String>,
    /// The active account's status.
    pub status: TokenStatusView,
    /// Every saved token, oldest first.
    pub accounts: Vec<ClaudeAccountView>,
    /// This month's subscription calls at API prices, by the CLI's
    /// estimates (information only), e.g. `$18.40`.
    pub estimate_this_month: String,
}

/// `6 Des 2026`.
#[cfg(feature = "ssr")]
fn day(at: time::OffsetDateTime) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    let day = at.to_offset(studio::SCHEDULE_OFFSET);
    format!(
        "{} {} {}",
        day.day(),
        MONTHS[usize::from(u8::from(day.month())) - 1],
        day.year()
    )
}

#[cfg(feature = "ssr")]
fn status_view(status: studio::ClaudeTokenStatus) -> TokenStatusView {
    match status {
        studio::ClaudeTokenStatus::Missing => TokenStatusView::Missing,
        studio::ClaudeTokenStatus::Valid { checked_at } => TokenStatusView::Valid {
            checked: day(checked_at),
        },
        studio::ClaudeTokenStatus::LimitReached { until } => TokenStatusView::LimitReached {
            at: studio::wib_clock(until),
        },
    }
}

#[cfg(feature = "ssr")]
fn view(settings: studio::ClaudeSettings) -> ClaudeSettingsView {
    let accounts = settings
        .accounts
        .into_iter()
        .map(|account| ClaudeAccountView {
            id: account.id.get(),
            label: account.label,
            active: account.active,
            masked: account.masked,
            status: status_view(account.status),
            added: day(account.created_at),
            expires: day(account
                .created_at
                .replace_year(account.created_at.year() + 1)
                .unwrap_or(account.created_at + time::Duration::days(365))),
        })
        .collect();
    ClaudeSettingsView {
        backend: settings.backend.into(),
        account: settings.account,
        token: settings.token,
        status: status_view(settings.status),
        accounts,
        estimate_this_month: settings.estimate_this_month.to_string(),
    }
}

/// The tab's state: `POST /api/claude`.
#[server(endpoint = "claude")]
pub async fn load_claude_settings() -> Result<ClaudeSettingsView, ServerFnError> {
    Ok(view(studio()?.claude_settings().await.map_err(internal)?))
}

/// Sends every Claude job to `backend`: `POST /api/claude/backend`.
#[server(endpoint = "claude/backend", input = Json)]
pub async fn set_claude_backend(backend: BackendChoice) -> Result<(), ServerFnError> {
    studio()?
        .set_claude_backend(backend.into())
        .await
        .map_err(internal)
}
