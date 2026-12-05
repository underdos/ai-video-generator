//! Smoke tests: Pengaturan · Telegram (S2-06 `F9ZTFP`) renders the bot
//! setup steps and the notification toggles, saving the toggles reaches
//! Studio, the page notes the web UI's address for message links, and it
//! shows the one-time code that links the Operator's chat.
//! Notifications and gate actions are tested at the Studio seam and in the
//! bot's own tests.

mod common;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use providers::telegram::Chat;
use serde_json::json;
use studio::{NicheSettings, Studio};

async fn studio(url: &str) -> Studio {
    Studio::new(db::connect(url).await.expect("connect"))
}

#[tokio::test]
async fn the_telegram_tab_shows_the_steps_and_the_notification_toggles() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/pengaturan/telegram", Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="F9ZTFP""#), "{html}");
    assert!(html.contains("Hubungkan bot Telegram"));
    assert!(html.contains("Buat bot lewat @BotFather"));
    assert!(html.contains("Kirim /start ke bot dari akun Anda"));
    assert!(html.contains("Kirim notifikasi untuk"));
    for toggle in [
        "Review Gate menunggu",
        "Final Video siap",
        "Produksi gagal",
        "Batas pengeluaran",
        "Autopilot menyetujui",
    ] {
        assert!(html.contains(toggle), "{toggle}");
    }
    assert!(html.contains("Kirim pesan tes"));
    // The API Keys tab links here.
    let api_keys = request(&app, "GET", "/pengaturan", Some(&session), &[]).await;
    assert!(api_keys.body.contains(r#"href="/pengaturan/telegram""#));
    app.shutdown().await;
}

#[tokio::test]
async fn saving_the_toggles_reaches_studio_and_the_web_address_is_noted() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let saved = request_json(
        &app,
        "/api/telegram/notifications",
        &session,
        &json!({ "form": {
            "gate_waiting": true,
            "final_video": false,
            "failed": true,
            "spending": false,
            "autopilot_summary": true,
        }}),
    )
    .await;
    let loaded = request(&app, "POST", "/api/telegram", Some(&session), &[]).await;

    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(loaded.status, 200, "{}", loaded.body);
    let settings = studio(&test_db.url)
        .await
        .telegram_settings()
        .await
        .unwrap();
    let toggles = settings.notifications;
    assert!(toggles.gate_waiting && toggles.failed && toggles.autopilot_summary);
    assert!(!toggles.final_video && !toggles.spending);
    let addr = app.http_addr().unwrap();
    assert_eq!(settings.web_url, Some(format!("http://{addr}")));
    app.shutdown().await;
}

#[tokio::test]
async fn while_no_chat_is_linked_the_tab_shows_the_one_time_link_code() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let loaded = request(&app, "POST", "/api/telegram", Some(&session), &[]).await;

    assert_eq!(loaded.status, 200, "{}", loaded.body);
    let view: serde_json::Value = serde_json::from_str(&loaded.body).unwrap();
    let code = studio(&test_db.url)
        .await
        .telegram_link_code()
        .await
        .unwrap()
        .code;
    assert_eq!(view["link_code"], json!(code), "{view}");
    app.shutdown().await;
}

#[tokio::test]
async fn with_a_chat_linked_the_schedule_reminder_mentions_telegram() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let niche = studio
        .create_niche(NicheSettings {
            name: "Horor Urban Legend".into(),
            content_direction: "Kisah horor dan urban legend Indonesia.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    let mut gates = studio.niche(niche).await.unwrap().unwrap().review_gates;
    gates.idea = studio::GateMode::Autopilot;
    studio.edit_review_gates(niche, gates).await.unwrap();
    let code = studio.telegram_link_code().await.unwrap().code;
    studio
        .link_telegram_chat(
            &Chat {
                id: 51_234_567,
                private: true,
                name: "Rina".into(),
            },
            &code,
        )
        .await
        .unwrap();

    let reply = request(
        &app,
        "GET",
        &format!("/niche/{}/jadwal", niche.get()),
        Some(&session),
        &[],
    )
    .await;

    assert!(
        reply
            .body
            .contains("lalu menunggu Anda (notifikasi Telegram)."),
        "{}",
        reply.body
    );
    app.shutdown().await;
}
