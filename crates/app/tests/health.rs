//! The health endpoint reports app and database status (used later by CD).

mod common;

use common::{get, start_serve};
use db::testing::TestDb;

#[tokio::test]
async fn health_reports_app_and_database_ok_after_startup() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;

    let (status, body) = get(&app, "/health").await;

    assert_eq!(status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(json["database"]["status"], "ok");
    assert_eq!(json["database"]["pending_migrations"], 0);

    app.shutdown().await;
}

#[tokio::test]
async fn health_reports_database_unavailable_when_postgres_is_unreachable() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    // Postgres goes away after startup.
    drop(test_db);

    let (status, body) = get(&app, "/health").await;

    assert_eq!(status, 503);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["status"], "degraded");
    assert_eq!(json["database"]["status"], "unavailable");

    app.shutdown().await;
}
