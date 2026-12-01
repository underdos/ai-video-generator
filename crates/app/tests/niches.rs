//! Smoke tests: the Niche screens (S1-05 `yvwLz`, S1-06 `y6aQI`, S1-07
//! `i3anS`) render what Studio holds, and saving reaches Studio. The rules
//! themselves are tested at the Studio seam.

mod common;

use common::{Reply, request, signed_in_cookie, start_serve};
use db::testing::TestDb;
use serde_json::json;
use studio::{NicheSettings, Studio};

async fn studio(url: &str) -> Studio {
    Studio::new(db::connect(url).await.expect("connect"))
}

fn horror() -> NicheSettings {
    NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        avoid_list: vec!["politik".into(), "bunuh diri".into()],
        ..NicheSettings::default()
    }
}

#[tokio::test]
async fn without_niches_the_list_shows_the_empty_state() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/niche", Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="nFIUT""#), "{html}");
    assert!(html.contains("Belum ada Niche"));
    assert!(html.contains("Buat Niche"));
    assert!(html.contains(r#"href="/niche/baru""#));
    app.shutdown().await;
}

#[tokio::test]
async fn the_list_shows_each_niche_with_its_format() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let id = studio(&test_db.url)
        .await
        .create_niche(horror())
        .await
        .unwrap();

    let reply = request(&app, "GET", "/niche", Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(!html.contains("Belum ada Niche"), "{html}");
    assert!(html.contains("Horor Urban Legend"));
    assert!(html.contains("Kisah horor dan urban legend Indonesia."));
    assert!(html.contains("9:16 · 60 dtk"));
    assert!(html.contains(&format!(r#"href="/niche/{}""#, id.get())));
    app.shutdown().await;
}

#[tokio::test]
async fn the_editor_shows_a_niche_in_the_general_tab() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let id = studio(&test_db.url)
        .await
        .create_niche(horror())
        .await
        .unwrap();

    let reply = request(
        &app,
        "GET",
        &format!("/niche/{}", id.get()),
        Some(&session),
        &[],
    )
    .await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="i3anS""#), "{html}");
    // Tabs: only Umum works in this slice.
    assert!(html.contains("Umum"));
    assert!(html.contains("Gaya &amp; Suara"));
    assert!(html.contains("Musik &amp; SFX"));
    // The Niche's settings.
    assert!(html.contains("Horor Urban Legend"));
    assert!(html.contains("Word Budget ≈ 150 kata"));
    assert!(html.contains("Hook"));
    assert!(html.contains("Payoff"));
    assert!(html.contains("politik"));
    assert!(html.contains("bunuh diri"));
    assert!(html.contains("3.00"));
    // The fixed Content Rules.
    assert!(html.contains("Tidak menggambarkan orang nyata yang bisa dikenali"));
    app.shutdown().await;
}

#[tokio::test]
async fn a_new_niche_starts_from_the_default_story_template() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/niche/baru", Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="i3anS""#), "{html}");
    assert!(html.contains("Niche Baru"));
    assert_in_order(&html, &["Hook", "Build", "Payoff", "CTA"]);
    app.shutdown().await;
}

#[tokio::test]
async fn an_unknown_niche_is_not_found() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/niche/999", Some(&session), &[]).await;

    assert!(reply.body.contains("Niche tidak ditemukan"), "{reply:?}");
    app.shutdown().await;
}

#[tokio::test]
async fn saving_the_editor_creates_and_then_edits_the_niche_in_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let mut niche = json!({
        "name": "Sains Anak",
        "content_direction": "Penjelasan sains sederhana untuk anak 7–10 tahun.",
        "language": "en",
        "aspect_ratio": "16:9",
        "duration_seconds": 90,
        "story_template": [
            { "name": "Hook", "description": "Pertanyaan", "optional": false },
            { "name": "Penjelasan", "description": "", "optional": false }
        ],
        "avoid_list": ["politik"],
        "video_budget": "2.40"
    });

    let created = save(&app, &session, None, &niche).await;
    assert_eq!(created.status, 200, "{created:?}");
    let studio = studio(&test_db.url).await;
    let niches = studio.niches().await.unwrap();
    assert_eq!(niches.len(), 1);
    let id = niches[0].id;
    assert_eq!(niches[0].settings.name, "Sains Anak");
    assert_eq!(niches[0].settings.format.duration_seconds, 90);
    assert_eq!(niches[0].settings.video_budget.cents(), 240);
    assert!(created.body.contains(&id.get().to_string()), "{created:?}");

    niche["duration_seconds"] = json!(200);
    niche["video_budget"] = json!("gratis");
    let refused = save(&app, &session, Some(id.get()), &niche).await;
    assert!(refused.body.contains("Duration"), "{refused:?}");
    assert!(refused.body.contains("VideoBudget"), "{refused:?}");

    niche["duration_seconds"] = json!(120);
    niche["video_budget"] = json!("5");
    save(&app, &session, Some(id.get()), &niche).await;
    let saved = studio.niche(id).await.unwrap().unwrap().settings;
    assert_eq!(saved.format.duration_seconds, 120);
    assert_eq!(saved.video_budget.cents(), 500);
    app.shutdown().await;
}

async fn save(
    app: &app::Running,
    session: &str,
    id: Option<i64>,
    niche: &serde_json::Value,
) -> Reply {
    common::request_json(
        app,
        "/api/niche/save",
        session,
        &json!({ "id": id, "niche": niche }),
    )
    .await
}

fn assert_in_order(haystack: &str, needles: &[&str]) {
    let mut from = 0;
    for needle in needles {
        let at = haystack[from..]
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} missing or out of order in:\n{haystack}"));
        from += at + needle.len();
    }
}
