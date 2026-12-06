//! Settings → Claude from the browser (S6-02, US 6–10): the backend choice,
//! the subscription token, and its status. Studio tests, encrypts, and
//! masks the token; this module only translates. The browser never
//! receives a saved token, only its mask.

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

/// What the tab shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeSettingsView {
    pub backend: BackendChoice,
    /// The saved token, masked; `None` until one is saved.
    pub token: Option<String>,
    pub status: TokenStatusView,
    /// This month's subscription calls at API prices, by the CLI's
    /// estimates (information only), e.g. `$18.40`.
    pub estimate_this_month: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveTokenOutcome {
    /// Claude took the token; it is saved encrypted.
    Saved(ClaudeSettingsView),
    Empty,
    /// Claude refused it, with the CLI's reason.
    Rejected {
        reason: String,
    },
    /// The CLI could not check it; nothing was saved.
    Unavailable {
        reason: String,
    },
}

#[cfg(feature = "ssr")]
fn view(settings: studio::ClaudeSettings) -> ClaudeSettingsView {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    let status = match settings.status {
        studio::ClaudeTokenStatus::Missing => TokenStatusView::Missing,
        studio::ClaudeTokenStatus::Valid { checked_at } => {
            let day = checked_at.to_offset(studio::SCHEDULE_OFFSET);
            TokenStatusView::Valid {
                checked: format!(
                    "{} {} {}",
                    day.day(),
                    MONTHS[usize::from(u8::from(day.month())) - 1],
                    day.year()
                ),
            }
        }
        studio::ClaudeTokenStatus::LimitReached { until } => TokenStatusView::LimitReached {
            at: studio::wib_clock(until),
        },
    };
    ClaudeSettingsView {
        backend: settings.backend.into(),
        token: settings.token,
        status,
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

/// Tests and saves the subscription token: `POST /api/claude/token`.
#[server(endpoint = "claude/token")]
pub async fn save_claude_token(token: String) -> Result<SaveTokenOutcome, ServerFnError> {
    use studio::SaveClaudeTokenError;

    match studio()?.save_claude_token(&token).await {
        Ok(settings) => Ok(SaveTokenOutcome::Saved(view(settings))),
        Err(SaveClaudeTokenError::Empty) => Ok(SaveTokenOutcome::Empty),
        Err(SaveClaudeTokenError::Rejected { reason }) => Ok(SaveTokenOutcome::Rejected { reason }),
        Err(SaveClaudeTokenError::Unavailable { reason }) => {
            Ok(SaveTokenOutcome::Unavailable { reason })
        }
        Err(SaveClaudeTokenError::Studio(error)) => Err(internal(error)),
    }
}
