//! Smoke tests: Pengaturan · Claude (S6-02 `kydox`) renders and reaches
//! Studio. Token checks and the backend switch are tested at the Studio
//! seam, the CLI adapter at Seam 2 with a fake `claude`; here no CLI is
//! installed, so a pasted token cannot be checked and is not saved.

mod common;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;

const TOKEN: &str = "sk-ant-oat01-Zq3vB7nM2kL9pX4tR8wY1cF6hJ0sD5gA2eU7iO3lK9mN4bV8xC1zQ8vZ";

#[tokio::test]
async fn the_claude_tab_shows_the_backend_choice_and_the_token_steps() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let cookie = signed_in_cookie(&test_db.url).await;

    let page = request(&app, "GET", "/pengaturan/claude", Some(&cookie), &[]).await;

    assert_eq!(page.status, 200);
    for id in ["kydox", "CSf2S", "iDK9r", "YccRG", "NaCvY"] {
        assert!(
            page.body.contains(&format!(r#"data-pencil-id="{id}""#)),
            "{id}"
        );
    }
    assert!(page.body.contains("Langganan (Claude CLI)"));
    assert!(page.body.contains("claude setup-token"));
    assert!(page.body.contains("Belum diisi"));
    assert!(page.body.contains("Dihitung $0 terhadap budget"));
    app.shutdown().await;
}

#[tokio::test]
async fn a_token_the_cli_cannot_check_is_not_saved_and_the_backend_switches() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let cookie = signed_in_cookie(&test_db.url).await;

    let saved = request(
        &app,
        "POST",
        "/api/claude/token",
        Some(&cookie),
        &[("token", TOKEN)],
    )
    .await;
    let switched = request_json(
        &app,
        "/api/claude/backend",
        &cookie,
        &serde_json::json!({ "backend": "ApiKey" }),
    )
    .await;
    let settings = request(&app, "POST", "/api/claude", Some(&cookie), &[]).await;

    assert_eq!(saved.status, 200, "{saved:?}");
    assert!(saved.body.contains("Unavailable"), "{saved:?}");
    assert!(saved.body.contains("not installed"), "{saved:?}");
    assert!(!saved.body.contains(TOKEN));
    assert_eq!(switched.status, 200, "{switched:?}");
    assert!(
        settings.body.contains(r#""backend":"ApiKey""#),
        "{settings:?}"
    );
    assert!(settings.body.contains(r#""token":null"#), "{settings:?}");
    app.shutdown().await;
}

#[tokio::test]
async fn the_claude_tab_needs_a_session() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    signed_in_cookie(&test_db.url).await;

    let page = request(&app, "GET", "/pengaturan/claude", None, &[]).await;
    let save = request(&app, "POST", "/api/claude/token", None, &[("token", TOKEN)]).await;

    assert_eq!(page.location.as_deref(), Some("/login"));
    assert_eq!(save.location.as_deref(), Some("/login"));
    app.shutdown().await;
}
