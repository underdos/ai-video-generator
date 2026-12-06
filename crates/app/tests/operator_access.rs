//! Smoke tests: the setup wizard (S1-02 `ZgaEq`) and Login (S1-01 `qupck`)
//! reach Studio, and every other page and API needs a signed-in session.
//! The behaviour itself (lockout, lengths, ...) is tested at the Studio seam.

mod common;

use common::{OPERATOR_PASSWORD, request, signed_in_cookie, start_serve};
use db::testing::TestDb;

#[tokio::test]
async fn first_run_shows_the_setup_wizard_for_every_page() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;

    for path in ["/", "/login", "/niche"] {
        let reply = request(&app, "GET", path, None, &[]).await;
        assert_eq!(reply.status, 303, "{path}");
        assert_eq!(reply.location.as_deref(), Some("/setup"), "{path}");
    }

    let wizard = request(&app, "GET", "/setup", None, &[]).await;
    assert_eq!(wizard.status, 200);
    assert!(wizard.body.contains(r#"data-pencil-id="ZgaEq""#));
    assert!(wizard.body.contains(r#"data-pencil-id="VOsf5""#));
    assert!(wizard.body.contains("Buat password Operator"));
    assert!(wizard.body.contains("Minimal 12 karakter."));
    assert!(wizard.body.contains("Kekuatan:"));

    app.shutdown().await;
}

#[tokio::test]
async fn the_wizard_creates_the_password_signs_in_and_then_is_unreachable() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;

    let created = request(
        &app,
        "POST",
        "/api/setup",
        None,
        &[
            ("password", OPERATOR_PASSWORD),
            ("confirmation", OPERATOR_PASSWORD),
        ],
    )
    .await;
    assert_eq!(created.status, 200, "{created:?}");
    let session = created
        .cookies
        .iter()
        .find(|c| c.starts_with("avs_session="))
        .expect("session cookie")
        .clone();

    let home = request(&app, "GET", "/", Some(&session), &[]).await;
    assert_eq!(home.status, 200);
    assert!(home.body.contains("Produksi"));

    let again = request(&app, "GET", "/setup", Some(&session), &[]).await;
    assert_eq!(again.location.as_deref(), Some("/"));
    let signed_out = request(&app, "GET", "/setup", None, &[]).await;
    assert_eq!(signed_out.location.as_deref(), Some("/login"));

    app.shutdown().await;
}

#[tokio::test]
async fn pages_and_apis_redirect_to_login_without_a_session() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    signed_in_cookie(&test_db.url).await;

    for (method, path) in [
        ("GET", "/"),
        ("GET", "/niche"),
        ("GET", "/pengaturan"),
        ("POST", "/api/anything"),
    ] {
        let reply = request(&app, method, path, None, &[]).await;
        assert_eq!(reply.status, 303, "{method} {path}");
        assert_eq!(reply.location.as_deref(), Some("/login"), "{method} {path}");
    }
    let forged = request(&app, "GET", "/", Some("avs_session=forged"), &[]).await;
    assert_eq!(forged.location.as_deref(), Some("/login"));

    // Login itself, health, and static assets stay public.
    let login = request(&app, "GET", "/login", None, &[]).await;
    assert_eq!(login.status, 200);
    assert!(login.body.contains(r#"data-pencil-id="qupck""#));
    assert!(login.body.contains("Masuk"));
    assert_eq!(request(&app, "GET", "/health", None, &[]).await.status, 200);
    assert_ne!(
        request(&app, "GET", "/pkg/ai-video-generator.css", None, &[])
            .await
            .status,
        303
    );

    app.shutdown().await;
}

#[tokio::test]
async fn login_reports_a_wrong_password_and_signs_in_with_the_right_one() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    signed_in_cookie(&test_db.url).await;

    let wrong = request(
        &app,
        "POST",
        "/api/login",
        None,
        &[("password", "bukan-password-ini")],
    )
    .await;
    assert_eq!(wrong.status, 200);
    assert!(wrong.body.contains("WrongPassword"), "{wrong:?}");
    assert!(wrong.cookies.is_empty());

    let right = request(
        &app,
        "POST",
        "/api/login",
        None,
        &[("password", OPERATOR_PASSWORD)],
    )
    .await;
    let session = right
        .cookies
        .iter()
        .find(|c| c.starts_with("avs_session="))
        .expect("session cookie")
        .clone();
    let home = request(&app, "GET", "/", Some(&session), &[]).await;
    assert_eq!(home.status, 200);

    let login_again = request(&app, "GET", "/login", Some(&session), &[]).await;
    assert_eq!(login_again.location.as_deref(), Some("/"));

    app.shutdown().await;
}

#[tokio::test]
async fn settings_password_tab_changes_the_password_and_keeps_this_session() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let here = signed_in_cookie(&test_db.url).await;
    let elsewhere = sign_in(&app, OPERATOR_PASSWORD).await;

    let page = request(&app, "GET", "/pengaturan/password", Some(&here), &[]).await;
    assert_eq!(page.status, 200);
    assert!(page.body.contains(r#"data-pencil-id="j2m749""#));
    assert!(page.body.contains("Ganti password"));
    assert!(page.body.contains("Perangkat lain akan keluar"));

    let too_short = change_password(&app, &here, OPERATOR_PASSWORD, "pendek-11ch").await;
    assert!(too_short.body.contains("TooShort"), "{too_short:?}");
    let wrong = change_password(&app, &here, "bukan-password-ini", NEW_PASSWORD).await;
    assert!(wrong.body.contains("WrongPassword"), "{wrong:?}");

    let changed = change_password(&app, &here, OPERATOR_PASSWORD, NEW_PASSWORD).await;
    assert_eq!(changed.status, 200, "{changed:?}");
    assert!(changed.body.contains("Changed"), "{changed:?}");

    let still_here = request(&app, "GET", "/", Some(&here), &[]).await;
    assert_eq!(still_here.status, 200);
    let signed_out = request(&app, "GET", "/", Some(&elsewhere), &[]).await;
    assert_eq!(signed_out.location.as_deref(), Some("/login"));

    app.shutdown().await;
}

#[tokio::test]
async fn keluar_in_the_sidebar_signs_out_and_returns_to_login() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let home = request(&app, "GET", "/", Some(&session), &[]).await;
    assert!(home.body.contains(r#"data-pencil-id="sObkj""#));
    assert!(home.body.contains("Keluar"));

    let out = request(&app, "POST", "/api/sign_out", Some(&session), &[]).await;
    assert_eq!(out.location.as_deref(), Some("/login"), "{out:?}");
    assert!(out.cookies.iter().any(|c| c == "avs_session="), "{out:?}");

    let after = request(&app, "GET", "/", Some(&session), &[]).await;
    assert_eq!(after.location.as_deref(), Some("/login"));

    app.shutdown().await;
}

const NEW_PASSWORD: &str = "teh-manis-dingin-2027";

async fn sign_in(app: &app::Running, password: &str) -> String {
    let reply = request(app, "POST", "/api/login", None, &[("password", password)]).await;
    reply
        .cookies
        .into_iter()
        .find(|c| c.starts_with("avs_session="))
        .expect("session cookie")
}

async fn change_password(
    app: &app::Running,
    cookie: &str,
    current: &str,
    new: &str,
) -> common::Reply {
    request(
        app,
        "POST",
        "/api/change_password",
        Some(cookie),
        &[("current", current), ("new", new), ("confirmation", new)],
    )
    .await
}
