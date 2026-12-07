//! Smoke tests: the setup wizard's API Keys step (S1-03 `zHCAh`) and
//! Pengaturan · API Keys (S7-01 `cYlQv`, Provider Accounts) render and reach Studio, which
//! tests keys against the provider (here a mock server). Key behaviour is
//! tested at the Studio seam and the adapters at Seam 2.

mod common;

use app::Config;
use common::{OPERATOR_PASSWORD, request, signed_in_cookie, start_serve, start_serve_with};
use db::testing::TestDb;
use providers::keys::ProviderEndpoints;
use wiremock::matchers::{header, method, path};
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
    assert!(step.body.contains("Selesai — 2 key wajib belum valid"));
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
    assert!(settings.body.contains(r#"data-pencil-id="cYlQv""#));
    assert!(settings.body.contains(r#"data-pencil-id="CSf2S""#));
    assert!(settings.body.contains("••••••••7Qx2"));
    assert!(settings.body.contains("Kelola akun"));
    assert!(
        settings
            .body
            .contains("1 akun · Utama · dipakai bila backend Claude")
    );
    assert!(!settings.body.contains(ANTHROPIC_KEY));
    app.shutdown().await;
}

const FAL_PRIBADI: &str = "fal-pribadi-3f9a1c0d2e4b-c0de";
const FAL_KANTOR: &str = "fal-kantor-8b7d6e5f4a3b-7a41";

#[tokio::test]
async fn settings_keep_several_fal_accounts_with_one_active() {
    let test_db = TestDb::create().await;
    let fal = MockServer::start().await;
    for key in [FAL_PRIBADI, FAL_KANTOR] {
        Mock::given(method("GET"))
            .and(path("/v1/models/pricing"))
            .and(header("authorization", format!("Key {key}").as_str()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(r#"{"prices":[],"has_more":false}"#, "application/json"),
            )
            .mount(&fal)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/v1/models/pricing"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_raw(r#"{"detail":"Invalid API key"}"#, "application/json"),
        )
        .mount(&fal)
        .await;
    let mut config = Config::for_tests(&test_db.url);
    config.provider_endpoints = ProviderEndpoints::all_at(&fal.uri());
    let app = start_serve_with(config).await;
    let cookie = signed_in_cookie(&test_db.url).await;
    let add = |label: &'static str, key: &'static str| {
        let app = &app;
        let cookie = &cookie;
        async move {
            request(
                app,
                "POST",
                "/api/provider-accounts/add",
                Some(cookie),
                &[("provider", "fal"), ("label", label), ("key", key)],
            )
            .await
        }
    };

    let pribadi = add("Pribadi", FAL_PRIBADI).await;
    let kantor = add("Kantor", FAL_KANTOR).await;
    let rejected = add("Lain", "fal-typo-0000-0000-dead").await;
    let settings = request(&app, "GET", "/pengaturan", Some(&cookie), &[]).await;

    assert_eq!(pribadi.status, 200, "{pribadi:?}");
    assert!(kantor.body.contains("Done"), "{kantor:?}");
    assert!(kantor.body.contains("••••••••7a41"), "{kantor:?}");
    assert!(!kantor.body.contains(FAL_KANTOR));
    assert!(rejected.body.contains("Rejected"), "{rejected:?}");
    assert!(rejected.body.contains("401"), "{rejected:?}");
    assert!(settings.body.contains(r#"data-pencil-id="Hae3K""#), "group");
    assert!(settings.body.contains("2 akun"));
    assert!(settings.body.contains("Tambah akun"));
    assert!(settings.body.contains("Aktifkan"));
    assert!(settings.body.contains("Pribadi"));
    assert!(settings.body.contains("Kantor"));
    assert!(!settings.body.contains(FAL_PRIBADI));
    // Other providers keep their single row.
    assert!(settings.body.contains(r#"data-pencil-id="FDcvJ""#));

    // The active account (Pribadi, the first) is kept while Kantor exists.
    let first_id = pribadi
        .body
        .split(r#""id":"#)
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .expect("the account id")
        .to_owned();
    let refused = request(
        &app,
        "POST",
        "/api/provider-accounts/delete",
        Some(&cookie),
        &[("provider", "fal"), ("id", &first_id)],
    )
    .await;
    assert!(refused.body.contains("ActiveAccountInUse"), "{refused:?}");
    app.shutdown().await;
}

#[tokio::test]
async fn settings_save_a_google_gemini_account_tested_against_google() {
    const GOOGLE_KEY: &str = "AIzaSyD-test-0123456789abcdefXk2Q";
    let test_db = TestDb::create().await;
    let google = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .and(header("x-goog-api-key", GOOGLE_KEY))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(r#"{"models":[]}"#, "application/json"),
        )
        .expect(1)
        .mount(&google)
        .await;
    let mut config = Config::for_tests(&test_db.url);
    config.provider_endpoints = ProviderEndpoints::all_at(&google.uri());
    let app = start_serve_with(config).await;
    let cookie = signed_in_cookie(&test_db.url).await;

    let added = request(
        &app,
        "POST",
        "/api/provider-accounts/add",
        Some(&cookie),
        &[
            ("provider", "google"),
            ("label", "Pribadi"),
            ("key", GOOGLE_KEY),
        ],
    )
    .await;
    let settings = request(&app, "GET", "/pengaturan", Some(&cookie), &[]).await;

    assert!(added.body.contains("Done"), "{added:?}");
    assert!(added.body.contains("••••••••Xk2Q"), "{added:?}");
    assert!(!added.body.contains(GOOGLE_KEY));
    assert!(settings.body.contains("Google Gemini"));
    assert!(settings.body.contains("Nano Banana 2"));
    assert!(settings.body.contains("Pribadi"));
    assert!(!settings.body.contains(GOOGLE_KEY));

    app.shutdown().await;
}

#[tokio::test]
async fn settings_save_an_llm_custom_account_tested_against_its_own_server() {
    let test_db = TestDb::create().await;
    let llm = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"object":"list","data":[{"id":"qwen3-vl-32b","object":"model"}]}"#,
            "application/json",
        ))
        .mount(&llm)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"choices":[{"index":0,"message":{"role":"assistant","content":"{\"ok\": true}"},"finish_reason":"stop"}],"usage":{"prompt_tokens":30,"completion_tokens":6}}"#,
            "application/json",
        ))
        .expect(1)
        .mount(&llm)
        .await;
    let app = start_serve(&test_db.url).await;
    let cookie = signed_in_cookie(&test_db.url).await;
    let add = |model: &'static str| {
        let app = &app;
        let cookie = &cookie;
        let base_url = llm.uri();
        async move {
            request(
                app,
                "POST",
                "/api/provider-accounts/custom-llm/add",
                Some(cookie),
                &[
                    ("label", "Server rumah"),
                    ("base_url", &base_url),
                    ("model", model),
                    ("key", ""),
                ],
            )
            .await
        }
    };

    let missing = add("qwen3-vl-8b").await;
    let added = add("qwen3-vl-32b").await;
    let settings = request(&app, "GET", "/pengaturan", Some(&cookie), &[]).await;

    assert!(missing.body.contains("ModelMissing"), "{missing:?}");
    assert!(missing.body.contains("qwen3-vl-32b"), "{missing:?}");
    assert!(added.body.contains("Done"), "{added:?}");
    assert!(settings.body.contains(r#"data-pencil-id="ezo3B""#), "group");
    assert!(settings.body.contains(r#"data-pencil-id="t7sCLq""#), "row");
    assert!(settings.body.contains("LLM Custom"));
    assert!(settings.body.contains("Server rumah"));
    assert!(settings.body.contains("tanpa API key"));
    assert!(
        settings
            .body
            .contains(&format!("qwen3-vl-32b · {}/v1", llm.uri())),
        "detail"
    );

    app.shutdown().await;
}

#[tokio::test]
async fn settings_save_a_runware_account_tested_against_runware_s8_01() {
    const RUNWARE_KEY: &str = "rw-test-0123456789abcdefrW9t";
    let test_db = TestDb::create().await;
    let runware = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/"))
        .and(header("authorization", format!("Bearer {RUNWARE_KEY}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"data":[{"taskType":"accountManagement","operation":"getDetails","balance":20.0}]}"#,
            "application/json",
        ))
        .expect(1)
        .mount(&runware)
        .await;
    let mut config = Config::for_tests(&test_db.url);
    config.provider_endpoints = ProviderEndpoints::all_at(&runware.uri());
    let app = start_serve_with(config).await;
    let cookie = signed_in_cookie(&test_db.url).await;

    let added = request(
        &app,
        "POST",
        "/api/provider-accounts/add",
        Some(&cookie),
        &[
            ("provider", "runware"),
            ("label", "Utama"),
            ("key", RUNWARE_KEY),
        ],
    )
    .await;
    let settings = request(&app, "GET", "/pengaturan", Some(&cookie), &[]).await;

    assert!(added.body.contains("Done"), "{added:?}");
    assert!(added.body.contains("••••••••rW9t"), "{added:?}");
    assert!(!added.body.contains(RUNWARE_KEY));
    // The Runware group (`s4Na2J`) shows its account row (`F8qRZk`) and
    // its note (`z6mJKQ`) even with one account.
    assert!(
        settings.body.contains(r#"data-pencil-id="s4Na2J""#),
        "group"
    );
    assert!(settings.body.contains(r#"data-pencil-id="F8qRZk""#), "row");
    assert!(settings.body.contains(r#"data-pencil-id="z6mJKQ""#), "note");
    assert!(settings.body.contains("Runware"));
    assert!(settings.body.contains("Top-up mulai $20."));
    assert!(
        settings
            .body
            .contains("buat key baru di runware.ai bila itu terjadi.")
    );
    assert!(!settings.body.contains(RUNWARE_KEY));

    app.shutdown().await;
}
