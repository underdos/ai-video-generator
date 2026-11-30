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
