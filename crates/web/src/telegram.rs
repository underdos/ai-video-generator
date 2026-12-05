//! Telegram from the browser: the server functions behind Pengaturan ·
//! Telegram (S2-06) and the plain data they exchange. The bot token itself
//! is saved through [`crate::api_keys`] like any provider key. Studio
//! decides; this module only translates for the browser.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::api_keys::SavedKey;

/// The Telegram tab of Pengaturan.
pub const TELEGRAM_SETTINGS_PATH: &str = "/pengaturan/telegram";

/// Which events send a message, as the toggles show them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationForm {
    pub gate_waiting: bool,
    pub final_video: bool,
    pub failed: bool,
    pub spending: bool,
    pub autopilot_summary: bool,
}

/// What the tab shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramView {
    /// The bot token, masked; `None` until one is saved.
    pub token: Option<SavedKey>,
    /// `@username` of the bot, once known.
    pub bot: Option<String>,
    /// The linked chat's name; `None` while waiting for `/start <code>`.
    pub chat: Option<String>,
    /// The one-time code to send as `/start <code>`, while no chat is
    /// linked.
    pub link_code: Option<String>,
    pub notifications: NotificationForm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TestMessageOutcome {
    Sent,
    NotLinked,
    /// Telegram refused it, with its reason.
    Refused(String),
}

/// The tab's state: `POST /api/telegram`. Also notes where the browser
/// reached the web UI, so messages link back to it.
#[server(endpoint = "telegram")]
pub async fn load_telegram() -> Result<TelegramView, ServerFnError> {
    let studio = studio()?;
    if let Some(origin) = request_origin() {
        studio
            .set_telegram_web_url(&origin)
            .await
            .map_err(internal)?;
    }
    let settings = studio.telegram_settings().await.map_err(internal)?;
    let token = match settings.token {
        studio::ApiKeyState::Empty => None,
        studio::ApiKeyState::Saved {
            masked,
            quota_used_percent,
        } => Some(SavedKey {
            masked,
            quota_used_percent,
            quota_warning: false,
        }),
    };
    let toggles = settings.notifications;
    let link_code = match settings.chat {
        Some(_) => None,
        None => Some(studio.telegram_link_code().await.map_err(internal)?.code),
    };
    Ok(TelegramView {
        link_code,
        token,
        bot: settings
            .bot_username
            .filter(|name| !name.is_empty())
            .map(|name| format!("@{name}")),
        chat: settings.chat.map(|chat| chat.name),
        notifications: NotificationForm {
            gate_waiting: toggles.gate_waiting,
            final_video: toggles.final_video,
            failed: toggles.failed,
            spending: toggles.spending,
            autopilot_summary: toggles.autopilot_summary,
        },
    })
}

/// Saves the notification toggles: `POST /api/telegram/notifications`.
#[server(endpoint = "telegram/notifications", input = Json)]
pub async fn save_telegram_notifications(form: NotificationForm) -> Result<(), ServerFnError> {
    studio()?
        .set_telegram_notifications(studio::NotificationToggles {
            gate_waiting: form.gate_waiting,
            final_video: form.final_video,
            failed: form.failed,
            spending: form.spending,
            autopilot_summary: form.autopilot_summary,
        })
        .await
        .map_err(internal)
}

/// Sends a test message to the linked chat: `POST /api/telegram/test`.
#[server(endpoint = "telegram/test")]
pub async fn send_telegram_test() -> Result<TestMessageOutcome, ServerFnError> {
    use studio::TelegramTestError;

    match studio()?.send_telegram_test().await {
        Ok(()) => Ok(TestMessageOutcome::Sent),
        Err(TelegramTestError::NotLinked) => Ok(TestMessageOutcome::NotLinked),
        Err(TelegramTestError::Provider(reason)) => Ok(TestMessageOutcome::Refused(reason)),
        Err(TelegramTestError::Studio(error)) => Err(internal(error)),
    }
}

/// Unlinks the chat, so another can send `/start <code>`:
/// `POST /api/telegram/unlink`.
#[server(endpoint = "telegram/unlink")]
pub async fn unlink_telegram_chat() -> Result<(), ServerFnError> {
    studio()?.unlink_telegram_chat().await.map_err(internal)
}

/// `https://host` as the browser reached the server (behind Caddy, from
/// `X-Forwarded-Proto` / `X-Forwarded-Host`).
#[cfg(feature = "ssr")]
fn request_origin() -> Option<String> {
    let parts = use_context::<http::request::Parts>()?;
    let header = |name: &str| {
        parts
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(|value| {
                value
                    .split(',')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            })
            .filter(|value| !value.is_empty())
    };
    let host = header("x-forwarded-host").or_else(|| header("host"))?;
    let scheme = header("x-forwarded-proto").unwrap_or_else(|| "http".to_owned());
    matches!(scheme.as_str(), "http" | "https").then(|| format!("{scheme}://{host}"))
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Telegram settings request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}
