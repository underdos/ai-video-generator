//! Operator access from the browser: the server functions behind the Login
//! (S1-01), Setup Wizard · Password (S1-02) and Pengaturan · Password
//! (S6-01) screens, the Sidebar's Keluar, and the session cookie. Studio decides; this module only translates for the browser.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The Login screen.
pub const LOGIN_PATH: &str = "/login";
/// The setup wizard's password step.
pub const SETUP_PATH: &str = "/setup";
/// The setup wizard's API Keys step, right after the password.
pub const SETUP_API_KEYS_PATH: &str = "/setup/api-keys";
/// Where the Operator lands after signing in or finishing the wizard.
pub const HOME_PATH: &str = "/";
/// Settings → Password.
pub const PASSWORD_SETTINGS_PATH: &str = "/pengaturan/password";

/// Shortest password the setup wizard accepts; Studio enforces it.
pub const MIN_PASSWORD_LENGTH: usize = 12;
#[cfg(feature = "ssr")]
const _: () = assert!(MIN_PASSWORD_LENGTH == studio::MIN_PASSWORD_LENGTH);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignInOutcome {
    /// Signed in; the browser is being redirected to the studio.
    SignedIn,
    /// No password yet; the browser is being redirected to the setup wizard.
    NotSetUp,
    WrongPassword {
        attempts_left: u32,
        lockout_minutes: i64,
    },
    LockedOut {
        /// Whole minutes until sign-in opens again, rounded up.
        retry_in_minutes: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CreatePasswordOutcome {
    /// Created and signed in; the browser is being redirected.
    Created,
    TooShort,
    Mismatch,
    /// The password exists already; the browser is being redirected to login.
    AlreadySet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangePasswordOutcome {
    /// Changed; this browser stays signed in, the others are signed out.
    Changed {
        other_sessions_signed_out: u64,
    },
    WrongPassword {
        attempts_left: u32,
        lockout_minutes: i64,
    },
    LockedOut {
        /// Whole minutes until password checks open again, rounded up.
        retry_in_minutes: i64,
    },
    TooShort,
    Mismatch,
}

/// Login: `POST /api/login`.
#[server(endpoint = "login")]
pub async fn sign_in(password: String) -> Result<SignInOutcome, ServerFnError> {
    use studio::{LOCKOUT, SignInError};

    match studio()?.sign_in(&password).await {
        Ok(session) => {
            session_cookie::start(&session);
            leptos_axum::redirect(HOME_PATH);
            Ok(SignInOutcome::SignedIn)
        }
        Err(SignInError::NotSetUp) => {
            leptos_axum::redirect(SETUP_PATH);
            Ok(SignInOutcome::NotSetUp)
        }
        Err(SignInError::WrongPassword { attempts_left }) => Ok(SignInOutcome::WrongPassword {
            attempts_left,
            lockout_minutes: LOCKOUT.whole_minutes(),
        }),
        Err(SignInError::LockedOut { retry_after }) => Ok(SignInOutcome::LockedOut {
            retry_in_minutes: whole_minutes_up(retry_after),
        }),
        Err(SignInError::Studio(error)) => Err(internal(error)),
    }
}

/// Setup wizard, password step: `POST /api/setup`.
#[server(endpoint = "setup")]
pub async fn create_password(
    password: String,
    confirmation: String,
) -> Result<CreatePasswordOutcome, ServerFnError> {
    use studio::CreatePasswordError;

    match studio()?.create_password(&password, &confirmation).await {
        Ok(session) => {
            session_cookie::start(&session);
            leptos_axum::redirect(SETUP_API_KEYS_PATH);
            Ok(CreatePasswordOutcome::Created)
        }
        Err(CreatePasswordError::TooShort { .. }) => Ok(CreatePasswordOutcome::TooShort),
        Err(CreatePasswordError::Mismatch) => Ok(CreatePasswordOutcome::Mismatch),
        Err(CreatePasswordError::AlreadySet) => {
            leptos_axum::redirect(LOGIN_PATH);
            Ok(CreatePasswordOutcome::AlreadySet)
        }
        Err(CreatePasswordError::Studio(error)) => Err(internal(error)),
    }
}

/// Settings → Password: `POST /api/change_password`. The session making
/// the change stays signed in.
#[server(endpoint = "change_password")]
pub async fn change_password(
    current: String,
    new: String,
    confirmation: String,
) -> Result<ChangePasswordOutcome, ServerFnError> {
    use studio::{ChangePasswordError, LOCKOUT};

    let session = session_cookie::current().ok_or_else(|| internal("no session cookie"))?;
    match studio()?
        .change_password(&session, &current, &new, &confirmation)
        .await
    {
        Ok(changed) => Ok(ChangePasswordOutcome::Changed {
            other_sessions_signed_out: changed.other_sessions_signed_out,
        }),
        Err(ChangePasswordError::WrongPassword { attempts_left }) => {
            Ok(ChangePasswordOutcome::WrongPassword {
                attempts_left,
                lockout_minutes: LOCKOUT.whole_minutes(),
            })
        }
        Err(ChangePasswordError::LockedOut { retry_after }) => {
            Ok(ChangePasswordOutcome::LockedOut {
                retry_in_minutes: whole_minutes_up(retry_after),
            })
        }
        Err(ChangePasswordError::TooShort { .. }) => Ok(ChangePasswordOutcome::TooShort),
        Err(ChangePasswordError::Mismatch) => Ok(ChangePasswordOutcome::Mismatch),
        Err(ChangePasswordError::Studio(error)) => Err(internal(error)),
    }
}

/// The Sidebar's Keluar: `POST /api/sign_out`. Ends this browser's
/// session and returns to Login.
#[server(endpoint = "sign_out")]
pub async fn sign_out() -> Result<(), ServerFnError> {
    if let Some(session) = session_cookie::current() {
        studio()?.sign_out(&session).await.map_err(internal)?;
    }
    session_cookie::end();
    leptos_axum::redirect(LOGIN_PATH);
    Ok(())
}

#[cfg(feature = "ssr")]
fn whole_minutes_up(duration: time::Duration) -> i64 {
    (duration.whole_seconds() + 59).div_euclid(60).max(1)
}

/// The `HttpOnly` cookie that carries the session token.
#[cfg(feature = "ssr")]
pub mod session_cookie {
    use http::header::{COOKIE, SET_COOKIE};
    use http::{HeaderMap, HeaderValue};
    use leptos::prelude::use_context;

    pub const NAME: &str = "avs_session";

    /// The session token the browser sent, if any.
    pub fn token(headers: &HeaderMap) -> Option<&str> {
        headers
            .get_all(COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find_map(|(name, value)| (name == NAME).then_some(value))
    }

    /// The session token of the request the current server function serves.
    pub(super) fn current() -> Option<String> {
        let parts = use_context::<http::request::Parts>()?;
        token(&parts.headers).map(str::to_owned)
    }

    /// Sends the session cookie with the current server function response.
    /// It is `Secure` when the request came through HTTPS (Caddy sets
    /// `X-Forwarded-Proto`).
    pub(super) fn start(session: &studio::SessionToken) {
        let secure = use_context::<http::request::Parts>().is_some_and(|parts| {
            parts
                .headers
                .get("x-forwarded-proto")
                .is_some_and(|proto| proto == "https")
        });
        send(
            session.as_str(),
            studio::SESSION_LIFETIME.whole_seconds(),
            secure,
        );
    }

    /// Tells the browser to forget the session cookie.
    pub(super) fn end() {
        send("", 0, false);
    }

    fn send(value: &str, max_age: i64, secure: bool) {
        let cookie = format!(
            "{NAME}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{}",
            if secure { "; Secure" } else { "" },
        );
        if let (Some(response), Ok(cookie)) = (
            use_context::<leptos_axum::ResponseOptions>(),
            HeaderValue::from_str(&cookie),
        ) {
            response.append_header(SET_COOKIE, cookie);
        }
    }
}
