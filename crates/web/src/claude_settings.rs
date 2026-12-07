//! Settings → Claude & LLM from the browser (S6-02, S7-02, S8-02; spec #41
//! US 6–10, spec #54 US 7–8, spec #64 US 14–17): the language model per
//! task, the backend choice, the subscription tokens and their status. Tokens are Provider Accounts of `KeyProvider::ClaudeSubscription`,
//! added, activated, replaced and deleted with the account server functions
//! in `api_keys`. Studio tests, encrypts, and masks the tokens; this module
//! only translates. The browser never receives a saved token, only its mask.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::api_keys::AccountView;

/// The Claude & LLM tab of Pengaturan.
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

/// A language model a task can go to; mirrors `studio::LanguageModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelChoice {
    Claude,
    /// The active LLM Custom account.
    CustomLlm,
}

#[cfg(feature = "ssr")]
impl From<studio::LanguageModel> for ModelChoice {
    fn from(model: studio::LanguageModel) -> Self {
        match model {
            studio::LanguageModel::Claude => ModelChoice::Claude,
            studio::LanguageModel::CustomLlm => ModelChoice::CustomLlm,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<ModelChoice> for studio::LanguageModel {
    fn from(choice: ModelChoice) -> Self {
        match choice {
            ModelChoice::Claude => studio::LanguageModel::Claude,
            ModelChoice::CustomLlm => studio::LanguageModel::CustomLlm,
        }
    }
}

/// A task given to Claude or LLM Custom; mirrors `studio::LanguageTask`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskChoice {
    /// Penulisan: Story, Story check and fit, Publish Kit.
    Writing,
    /// Quality Check of Scene visuals.
    Quality,
}

#[cfg(feature = "ssr")]
impl From<TaskChoice> for studio::LanguageTask {
    fn from(task: TaskChoice) -> Self {
        match task {
            TaskChoice::Writing => studio::LanguageTask::Writing,
            TaskChoice::Quality => studio::LanguageTask::Quality,
        }
    }
}

/// The active LLM Custom account, as the per-task card names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomLlmView {
    /// E.g. `Server rumah`.
    pub label: String,
    /// E.g. `qwen3-vl-32b`.
    pub model: String,
}

/// What became of moving a task to another language model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageModelOutcome {
    Done,
    /// LLM Custom needs a saved account first.
    NoCustomLlmAccount,
    /// The active LLM Custom account's model failed the image test, so
    /// Quality Check stays on Claude; `message` is the alert's text
    /// ([`cannot_read_images`]).
    CannotReadImages {
        message: String,
    },
}

/// The alert's text when LLM Custom fails the image test (spec #64, US
/// 15), with the server's own message.
pub fn cannot_read_images(label: &str, model: &str, reason: &str) -> String {
    let reason = reason.trim();
    let mut message = format!(
        "“{label}” ({model}) menolak gambar uji: model ini tidak bisa membaca gambar. \
         Quality Check tetap memakai Claude."
    );
    if !reason.is_empty() {
        message.push_str(&format!(" Pesan server: {reason}"));
    }
    message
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

/// One saved subscription token: its Provider Account, as an account row
/// shows it, and what only tokens have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeAccountView {
    pub account: AccountView,
    pub status: TokenStatusView,
    /// When the token stops working, e.g. `6 Des 2027`.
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
    /// Who does Penulisan.
    pub writer_model: ModelChoice,
    /// Who does the Quality Check.
    pub quality_model: ModelChoice,
    /// The active LLM Custom account; `None` until one is saved.
    pub custom_llm: Option<CustomLlmView>,
}

#[cfg(feature = "ssr")]
use crate::server::wib_date as day;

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
    let writer_model = settings.language_model(studio::LanguageTask::Writing);
    let quality_model = settings.language_model(studio::LanguageTask::Quality);
    let accounts = settings
        .accounts
        .into_iter()
        .map(|claude| ClaudeAccountView {
            account: crate::api_keys::account_view(claude.account),
            status: status_view(claude.status),
            expires: day(claude.expires_at),
        })
        .collect();
    ClaudeSettingsView {
        backend: settings.backend.into(),
        account: settings.account,
        token: settings.token,
        status: status_view(settings.status),
        accounts,
        estimate_this_month: settings.estimate_this_month.to_string(),
        writer_model: writer_model.into(),
        quality_model: quality_model.into(),
        custom_llm: settings.custom_llm.map(|account| CustomLlmView {
            label: account.label,
            model: account.model.unwrap_or_default(),
        }),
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

/// Gives `task` to `model` from the next step on:
/// `POST /api/claude/language-model`.
#[server(endpoint = "claude/language-model", input = Json)]
pub async fn set_language_model(
    task: TaskChoice,
    model: ModelChoice,
) -> Result<LanguageModelOutcome, ServerFnError> {
    match studio()?
        .set_language_model(task.into(), model.into())
        .await
    {
        Ok(()) => Ok(LanguageModelOutcome::Done),
        Err(studio::LanguageModelError::NoCustomLlmAccount) => {
            Ok(LanguageModelOutcome::NoCustomLlmAccount)
        }
        Err(studio::LanguageModelError::CannotReadImages {
            label,
            model,
            reason,
        }) => Ok(LanguageModelOutcome::CannotReadImages {
            message: cannot_read_images(&label, &model, &reason),
        }),
        Err(studio::LanguageModelError::Studio(error)) => Err(internal(error)),
    }
}
