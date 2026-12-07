//! Smoke tests: Pengaturan · Claude & LLM (S6-02 `kydox`, S7-02 `pa3h5`,
//! S8-02 `BtCy5`) renders
//! and reaches Studio. Token checks, accounts and the backend switch are
//! tested at the Studio seam, the CLI adapter at Seam 2 with a fake
//! `claude`. Here either no CLI is installed, so a pasted token cannot be
//! checked and is not saved, or a fake `claude` answers like a valid token.

mod common;

use std::path::PathBuf;

use common::{request, request_json, signed_in_cookie, start_serve, start_serve_with};
use db::testing::TestDb;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "sk-ant-oat01-Zq3vB7nM2kL9pX4tR8wY1cF6hJ0sD5gA2eU7iO3lK9mN4bV8xC1zQ8vZ";

/// A fake `claude` in a fresh directory that answers every call like the
/// recorded check of a valid token.
struct FakeClaude(PathBuf);

impl FakeClaude {
    fn valid_token() -> Self {
        let dir = std::env::temp_dir().join(format!("fake-claude-app-{}", uuid()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("answer.json"),
            include_str!("../../providers/tests/recorded/claude_cli/token_ok.json"),
        )
        .unwrap();
        let program = dir.join("claude");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\n/bin/cat > /dev/null\n/bin/cat '{}/answer.json'\n",
                dir.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self(dir)
    }

    fn program(&self) -> PathBuf {
        self.0.join("claude")
    }
}

impl Drop for FakeClaude {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn uuid() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        time::OffsetDateTime::now_utc().unix_timestamp_nanos()
    )
}

#[tokio::test]
async fn the_claude_tab_shows_the_backend_choice_and_the_token_steps() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let cookie = signed_in_cookie(&test_db.url).await;

    let page = request(&app, "GET", "/pengaturan/claude", Some(&cookie), &[]).await;

    assert_eq!(page.status, 200);
    for id in [
        "kydox", "CSf2S", "iDK9r", "YccRG", "buW4q", "rXuVk", "XOxke",
    ] {
        assert!(
            page.body.contains(&format!(r#"data-pencil-id="{id}""#)),
            "{id}"
        );
    }
    assert!(page.body.contains("Langganan (Claude CLI)"));
    assert!(page.body.contains("claude setup-token"));
    assert!(page.body.contains("Tambah token"));
    assert!(
        page.body.contains("Token baru · akun Claude"),
        "with no token saved, the form to add one is open"
    );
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
        "/api/provider-accounts/add",
        Some(&cookie),
        &[
            ("provider", "claude_subscription"),
            ("label", "Pribadi"),
            ("key", TOKEN),
        ],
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
    assert!(settings.body.contains(r#""accounts":[]"#), "{settings:?}");
    app.shutdown().await;
}

#[tokio::test]
async fn saved_tokens_are_listed_and_the_usage_limit_alert_names_the_active_account() {
    let test_db = TestDb::create().await;
    let claude = FakeClaude::valid_token();
    let mut config = app::Config::for_tests(&test_db.url);
    config.claude_bin = claude.program();
    let app = start_serve_with(config).await;
    let cookie = signed_in_cookie(&test_db.url).await;
    for (label, token) in [
        ("Pribadi", TOKEN),
        (
            "Kantor",
            "sk-ant-oat01-Hc5nT1wQ7rV3yB9mK2pL6dF0sG4jA8eU1iO5lX3zN7vC9bM2xQm3Tc",
        ),
    ] {
        let added = request(
            &app,
            "POST",
            "/api/provider-accounts/add",
            Some(&cookie),
            &[
                ("provider", "claude_subscription"),
                ("label", label),
                ("key", token),
            ],
        )
        .await;
        assert!(added.body.contains("Done"), "{added:?}");
        assert!(!added.body.contains(token));
    }
    // The subscription behind the active token reached its usage limit.
    let pool = sqlx::PgPool::connect(&test_db.url).await.unwrap();
    sqlx::query(
        "UPDATE provider_accounts SET usage_limit_until = now() + interval '2 hours' \
         WHERE provider = 'claude_subscription' AND active",
    )
    .execute(&pool)
    .await
    .unwrap();

    let page = request(&app, "GET", "/pengaturan/claude", Some(&cookie), &[]).await;

    assert_eq!(page.status, 200);
    for id in ["buW4q", "FXgw1", "dfD9v", "EifVc"] {
        assert!(
            page.body.contains(&format!(r#"data-pencil-id="{id}""#)),
            "{id}"
        );
    }
    assert!(page.body.contains("••••••••Q8vZ"));
    assert!(page.body.contains("••••••••m3Tc"));
    assert!(page.body.contains("Aktifkan"));
    assert!(page.body.contains("Ganti token"));
    assert!(
        page.body
            .contains("Batas pemakaian akun “Pribadi” tercapai")
    );
    assert!(page.body.contains("Aktifkan akun lain"));
    assert!(!page.body.contains(TOKEN));
    app.shutdown().await;
}

#[tokio::test]
async fn the_tab_shows_the_model_per_task_card_with_llm_custom_disabled_until_an_account_is_saved()
{
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let cookie = signed_in_cookie(&test_db.url).await;

    let page = request(&app, "GET", "/pengaturan/claude", Some(&cookie), &[]).await;
    let moved = request_json(
        &app,
        "/api/claude/language-model",
        &cookie,
        &serde_json::json!({ "task": "Writing", "model": "CustomLlm" }),
    )
    .await;
    let settings = request(&app, "POST", "/api/claude", Some(&cookie), &[]).await;

    assert_eq!(page.status, 200);
    for id in ["F7jAi", "H3R0m", "z9vwKu", "uM4yo", "iDK9r"] {
        assert!(
            page.body.contains(&format!(r#"data-pencil-id="{id}""#)),
            "{id}"
        );
    }
    assert!(page.body.contains("Claude &amp; LLM"), "tab and crumbs");
    assert!(page.body.contains("Model per tugas"));
    assert!(page.body.contains("Penulisan"));
    assert!(page.body.contains("Perlu model yang bisa membaca gambar"));
    assert!(page.body.contains("Selalu Claude"));
    assert!(
        !page.body.contains(r#"data-pencil-id="nFE3W""#),
        "no image test alert yet"
    );
    assert!(
        page.body
            .contains("Tambahkan akun LLM Custom di Pengaturan → API Keys")
    );
    assert!(
        page.body.find("F7jAi") < page.body.find("iDK9r"),
        "the card sits above the Claude card"
    );
    assert_eq!(moved.status, 200, "{moved:?}");
    assert!(moved.body.contains("NoCustomLlmAccount"), "{moved:?}");
    assert!(
        settings.body.contains(r#""writer_model":"Claude""#),
        "{settings:?}"
    );
    assert!(
        settings.body.contains(r#""custom_llm":null"#),
        "{settings:?}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn quality_check_stays_on_claude_when_the_llm_custom_model_refuses_the_test_image() {
    let test_db = TestDb::create().await;
    let llm = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"object":"list","data":[{"id":"qwen3-32b","object":"model"}]}"#,
            "application/json",
        ))
        .mount(&llm)
        .await;
    // A text-only model: it refuses the image test, but passes the
    // account's own check.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_string_contains("image_url"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"object":"error","message":"This model does not support image input.","type":"BadRequestError","code":400}"#,
            "application/json",
        ))
        .expect(1)
        .mount(&llm)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"choices":[{"index":0,"message":{"role":"assistant","content":"{\"ok\": true}"},"finish_reason":"stop"}]}"#,
            "application/json",
        ))
        .mount(&llm)
        .await;
    let app = start_serve(&test_db.url).await;
    let cookie = signed_in_cookie(&test_db.url).await;
    let added = request(
        &app,
        "POST",
        "/api/provider-accounts/custom-llm/add",
        Some(&cookie),
        &[
            ("label", "Server rumah"),
            ("base_url", &llm.uri()),
            ("model", "qwen3-32b"),
            ("key", ""),
        ],
    )
    .await;
    assert!(added.body.contains("Done"), "{added:?}");

    let moved = request_json(
        &app,
        "/api/claude/language-model",
        &cookie,
        &serde_json::json!({ "task": "Quality", "model": "CustomLlm" }),
    )
    .await;
    let settings = request(&app, "POST", "/api/claude", Some(&cookie), &[]).await;

    assert_eq!(moved.status, 200, "{moved:?}");
    assert!(moved.body.contains("CannotReadImages"), "{moved:?}");
    assert!(
        moved.body.contains(
            "“Server rumah” (qwen3-32b) menolak gambar uji: model ini tidak bisa membaca gambar. \
             Quality Check tetap memakai Claude."
        ),
        "{moved:?}"
    );
    assert!(
        moved
            .body
            .contains("This model does not support image input."),
        "the server's message: {moved:?}"
    );
    assert!(
        settings.body.contains(r#""quality_model":"Claude""#),
        "{settings:?}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn the_claude_tab_needs_a_session() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    signed_in_cookie(&test_db.url).await;

    let page = request(&app, "GET", "/pengaturan/claude", None, &[]).await;
    let settings = request(&app, "POST", "/api/claude", None, &[]).await;

    assert_eq!(page.location.as_deref(), Some("/login"));
    assert_eq!(settings.location.as_deref(), Some("/login"));
    app.shutdown().await;
}
