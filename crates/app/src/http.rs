//! The `serve` role's HTTP surface: health endpoint and the Leptos UI.

use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use db::PgPool;
use leptos::config::LeptosOptions;
use leptos_axum::{LeptosRoutes, generate_route_list};
use serde_json::{Value, json};
use tower_http::trace::TraceLayer;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    leptos: LeptosOptions,
}

impl FromRef<AppState> for LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos.clone()
    }
}

pub fn router(pool: PgPool, leptos: LeptosOptions) -> Router {
    let routes = generate_route_list(web::App);
    let state = AppState {
        pool,
        leptos: leptos.clone(),
    };
    Router::new()
        .route("/health", get(health))
        .leptos_routes(&state, routes, move || web::shell(leptos.clone()))
        .fallback(leptos_axum::file_and_error_handler::<AppState, _>(
            web::shell,
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// `GET /health`: 200 when the app and its database are healthy, else 503.
async fn health(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let database = match db::status(&state.pool).await {
        db::Status::Available { pending_migrations } => {
            json!({ "status": "ok", "pending_migrations": pending_migrations })
        }
        db::Status::Unavailable => json!({ "status": "unavailable" }),
    };
    let healthy = database["status"] == "ok";
    let body = json!({
        "status": if healthy { "ok" } else { "degraded" },
        "version": env!("CARGO_PKG_VERSION"),
        "database": database,
    });
    let code = if healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (code, Json(body))
}
