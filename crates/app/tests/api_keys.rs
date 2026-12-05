//! Smoke tests: the setup wizard's API Keys step (S1-03 `zHCAh`) and
//! Pengaturan · API Keys (S1-04 `HqoXy`) render and reach Studio, which
//! tests keys against the provider (here a mock server). Key behaviour is
//! tested at the Studio seam and the adapters at Seam 2.

mod common;

use app::Config;
use common::{OPERATOR_PASSWORD, request, signed_in_cookie, start_serve, start_serve_with};
use db::testing::TestDb;
use providers::keys::ProviderEndpoints;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ANTHROPIC_KEY: &str = "sk-ant-api03-k9X2mPq7Lr4vTz8Wn1Yc5Hb3Jd6Fg0Sa-7Qx2";

#[tokio::test]
async fn creating_the_password_leads_to_the_api_keys_step() {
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
    let session = created
        .cookies
        .iter()
        .find(|c| c.starts_with("avs_session="))
        .expect("session cookie")
        .clone();

    assert_eq!(created.location.as_deref(), Some("/setup/api-keys"));
    let step = request(&app, "GET", "/setup/api-keys", Some(&session), &[]).await;
    assert_eq!(step.status, 200);
    assert!(step.body.contains(r#"data-pencil-id="zHCAh""#));
    assert!(step.body.contains("Hubungkan provider AI"));
    for provider in [
        "Anthropic (Claude)",
        "fal.ai",
        "ElevenLabs",
        "YouTube Data API",
    ] {
        assert!(step.body.contains(provider), "{provider}");
    }
    assert!(step.body.contains("Belum diisi"));
    assert!(step.body.contains("Tes &amp; Simpan"));
    assert!(step.body.contains("Selesai — 3 key wajib belum valid"));
    assert!(step.body.contains("Backup master key Anda secara terpisah"));

    app.shutdown().await;
}

#[tokio::test]
async fn the_api_keys_step_needs_a_session() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    signed_in_cookie(&test_db.url).await;

    let page = request(&app, "GET", "/setup/api-keys", None, &[]).await;
    let save = request(
        &app,
        "POST",
        "/api/api-keys/save",
        None,
        &[("provider", "anthropic"), ("key", ANTHROPIC_KEY)],
    )
    .await;

    assert_eq!(page.location.as_deref(), Some("/login"));
    assert_eq!(save.location.as_deref(), Some("/login"));
    app.shutdown().await;
}

#[tokio::test]
async fn settings_save_a_key_the_provider_accepts_and_show_it_only_masked() {
    let test_db = TestDb::create().await;
    let anthropic = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"data":[],"has_more":false,"first_id":null,"last_id":null}"#,
            "application/json",
        ))
        .mount(&anthropic)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/models/pricing"))
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            r#"{"error":{"type":"authorization_error","message":"Invalid API key"}}"#,
            "application/json",
        ))
        .mount(&anthropic)
        .await;
    let mut config = Config::for_tests(&test_db.url);
    config.provider_endpoints = ProviderEndpoints::all_at(&anthropic.uri());
    let app = start_serve_with(config).await;
    let cookie = signed_in_cookie(&test_db.url).await;

    let saved = request(
        &app,
        "POST",
        "/api/api-keys/save",
        Some(&cookie),
        &[("provider", "anthropic"), ("key", ANTHROPIC_KEY)],
    )
    .await;
    let rejected = request(
        &app,
        "POST",
        "/api/api-keys/save",
        Some(&cookie),
        &[("provider", "fal"), ("key", "fal-key-typo-0000-c0de")],
    )
    .await;
    let settings = request(&app, "GET", "/pengaturan", Some(&cookie), &[]).await;

    assert_eq!(saved.status, 200, "{saved:?}");
    assert!(saved.body.contains("Saved"), "{saved:?}");
    assert!(saved.body.contains("••••••••7Qx2"), "{saved:?}");
    assert!(!saved.body.contains(ANTHROPIC_KEY));
    assert!(
        rejected.body.contains("401 Unauthorized: Invalid API key"),
        "{rejected:?}"
    );
    assert_eq!(settings.status, 200);
    assert!(settings.body.contains(r#"data-pencil-id="HqoXy""#));
    assert!(settings.body.contains(r#"data-pencil-id="CSf2S""#));
    assert!(settings.body.contains("••••••••7Qx2"));
    assert!(settings.body.contains("Ganti"));
    assert!(!settings.body.contains(ANTHROPIC_KEY));
    app.shutdown().await;
}
