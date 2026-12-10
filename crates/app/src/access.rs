//! The access guard: every studio page and API needs a signed-in Operator
//! (spec #1 US 2). Without a session, requests are redirected to Login, or
//! to the setup wizard on first run. Once the password exists, the wizard
//! is unreachable.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use leptos::server_fn::ServerFn;
use studio::{SetupState, Studio};
use web::operator_access::{
    CreatePassword, HOME_PATH, LOGIN_PATH, SETUP_PATH, SignIn, session_cookie,
};

pub async fn require_operator(State(studio): State<Studio>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    if is_public(&path) {
        return next.run(req).await;
    }
    let token = session_cookie::token(req.headers()).map(str::to_owned);
    match redirect_for(&studio, &path, token.as_deref()).await {
        Ok(None) => next.run(req).await,
        Ok(Some(target)) => Redirect::to(target).into_response(),
        Err(error) => {
            tracing::error!(%error, "access check failed");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

/// Where a request for `path` must go instead, if anywhere.
async fn redirect_for(
    studio: &Studio,
    path: &str,
    token: Option<&str>,
) -> Result<Option<&'static str>, studio::Error> {
    if studio.setup_state().await? == SetupState::NeedsPassword {
        return Ok((path != SETUP_PATH).then_some(SETUP_PATH));
    }
    let signed_in = match token {
        Some(token) => studio.session_is_valid(token).await?,
        None => false,
    };
    Ok(match path {
        SETUP_PATH | LOGIN_PATH if signed_in => Some(HOME_PATH),
        SETUP_PATH => Some(LOGIN_PATH),
        LOGIN_PATH => None,
        _ if signed_in => None,
        _ => Some(LOGIN_PATH),
    })
}

/// Reachable without a session: health checks, the browser bundle and
/// static assets, the Scene assets (vendor, Scene Kit, Look sample), and the
/// two server functions that create a session (Studio guards those itself).
fn is_public(path: &str) -> bool {
    path == "/health"
        || path == "/favicon.svg"
        || path.starts_with("/pkg/")
        || crate::scene_assets::is_public(path)
        || path == <SignIn as ServerFn>::PATH
        || path == <CreatePassword as ServerFn>::PATH
}
