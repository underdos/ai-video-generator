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

/// GETs `path` from a running app and returns the status code and body.
pub async fn get(app: &Running, path: &str) -> (u16, String) {
    let addr = app.http_addr().expect("role serves HTTP");
    let response = reqwest::get(format!("http://{addr}{path}"))
        .await
        .expect("request succeeds");
    let status = response.status().as_u16();
    let body = response.text().await.expect("body is text");
    (status, body)
}
