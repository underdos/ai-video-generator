//! Shared helpers for driving the app through its public seams:
//! `app::start` and real HTTP on an ephemeral port.

#![allow(dead_code)]

use app::{Config, Role, Running};

/// Starts the given role against `database_url` on an ephemeral port.
pub async fn start(database_url: &str, role: Role) -> Running {
    let config = Config::for_tests(database_url);
    app::start(config, role).await.expect("app starts")
}

pub async fn start_serve(database_url: &str) -> Running {
    start(database_url, Role::Serve).await
}

/// Starts the `serve` role with a hand-made configuration, e.g. provider
/// APIs on a mock server.
pub async fn start_serve_with(config: Config) -> Running {
    app::start(config, Role::Serve).await.expect("app starts")
}

/// What came back from one HTTP request. Redirects are not followed.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    /// The `Location` header of a redirect.
    pub location: Option<String>,
    /// The `name=value` part of every `Set-Cookie` header.
    pub cookies: Vec<String>,
    pub body: String,
}

/// GETs `path` without a session and returns the status code and body.
pub async fn get(app: &Running, path: &str) -> (u16, String) {
    let reply = request(app, "GET", path, None, &[]).await;
    (reply.status, reply.body)
}

/// Sends one request, optionally with a session cookie and a form body.
pub async fn request(
    app: &Running,
    method: &str,
    path: &str,
    cookie: Option<&str>,
    form: &[(&str, &str)],
) -> Reply {
    let addr = app.http_addr().expect("role serves HTTP");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client");
    let mut builder = client.request(
        method.parse().expect("method"),
        format!("http://{addr}{path}"),
    );
    if let Some(cookie) = cookie {
        builder = builder.header("cookie", cookie);
    }
    if !form.is_empty() {
        builder = builder.form(form);
    }
    reply(builder.send().await.expect("request succeeds")).await
}

/// POSTs `body` as JSON (for server functions with `input = Json`) with a
/// session cookie.
pub async fn request_json(
    app: &Running,
    path: &str,
    cookie: &str,
    body: &serde_json::Value,
) -> Reply {
    let addr = app.http_addr().expect("role serves HTTP");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client");
    let response = client
        .post(format!("http://{addr}{path}"))
        .header("cookie", cookie)
        .json(body)
        .send()
        .await
        .expect("request succeeds");
    reply(response).await
}

async fn reply(response: reqwest::Response) -> Reply {
    let header = |name: &str| {
        response
            .headers()
            .get_all(name)
            .iter()
            .filter_map(|v| v.to_str().ok().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let location = header("location").into_iter().next();
    let cookies = header("set-cookie")
        .into_iter()
        .map(|c| c.split(';').next().unwrap_or_default().to_owned())
        .collect();
    let status = response.status().as_u16();
    let body = response.text().await.expect("body is text");
    Reply {
        status,
        location,
        cookies,
        body,
    }
}

/// Creates the Operator password through Studio and returns a `Cookie`
/// header value for a signed-in session.
pub async fn signed_in_cookie(database_url: &str) -> String {
    let pool = db::connect(database_url).await.expect("connect");
    let session = studio::Studio::new(pool)
        .create_password(OPERATOR_PASSWORD, OPERATOR_PASSWORD)
        .await
        .expect("create the Operator password");
    format!(
        "{}={}",
        web::operator_access::session_cookie::NAME,
        session.as_str()
    )
}

pub const OPERATOR_PASSWORD: &str = "kopi-tubruk-2026";
