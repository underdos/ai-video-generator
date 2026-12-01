//! Operator access from the browser: the server functions behind the Login
//! (S1-01) and Setup Wizard · Password (S1-02) screens, and the session
//! cookie. Studio decides; this module only translates for the browser.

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
            retry_in_minutes: (retry_after.whole_seconds() + 59).div_euclid(60).max(1),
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

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "operator access failed");
    ServerFnError::new("Terjadi kesalahan di server.")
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
        let cookie = format!(
            "{NAME}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{}",
            session.as_str(),
            studio::SESSION_LIFETIME.whole_seconds(),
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
