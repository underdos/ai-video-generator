//! The Idea Gate screens (S2-01 `W9ARBI`, S2-02 `ghzDE`) and research from
//! *Produksi Baru* reach Studio. The gate's behaviour itself is tested at
//! the Studio seam.

mod common;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use serde_json::json;
use studio::{NicheId, NicheSettings, ProductionId, ProductionStatus, StartResearch, Step, Studio};

async fn niche(studio: &Studio) -> NicheId {
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    studio.create_niche(settings).await.unwrap()
}

/// A Dry Run researched up to its Idea Gate by a worker in the test.
async fn at_idea_gate(url: &str) -> (Studio, ProductionId) {
    let studio = Studio::new(db::connect(url).await.expect("connect"));
    let niche = niche(&studio).await;
    let id = studio
        .start_research(StartResearch {
            niche,
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    (studio, id)
}

#[tokio::test]
async fn the_idea_gate_shows_five_scored_ideas_with_trend_evidence() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (studio, id) = at_idea_gate(&test_db.url).await;
    let gate = studio.idea_gate(id).await.unwrap().unwrap();

    let path = format!("/produksi/{}/ide", id.get());
    let reply = request(&app, "GET", &path, Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="ghzDE""#), "{html}");
    assert_eq!(html.matches(r#"data-pencil-id="nXCJM""#).count(), 5);
    assert!(html.contains(&gate.ideas[0].title));
    assert!(html.contains("Trend Evidence · 3 sumber"));
    assert!(html.contains("Pilih Ide Ini"));
    assert!(html.contains("Riset ulang dengan arahan"));
    assert!(html.contains("Cocok Niche"));
    app.shutdown().await;
}

#[tokio::test]
async fn research_started_from_the_modal_shows_its_progress() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"));
    let niche = niche(&studio).await;

    let reply = request_json(
        &app,
        "/api/production/start",
        &session,
        &json!({ "form": {
            "niche_id": niche.get(),
            "research": true,
            "idea": "",
            "override_format": false,
            "aspect_ratio": "9:16",
            "duration_seconds": 15,
            "video_budget": "3.00",
            "dry_run": true,
        } }),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let started: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
    let id = started["Started"]["id"].as_i64().expect("started");

    let html = request(
        &app,
        "GET",
        &format!("/produksi/{id}/ide"),
        Some(&session),
        &[],
    )
    .await
    .body;
    assert!(html.contains(r#"data-pencil-id="W9ARBI""#), "{html}");
    assert!(html.contains("Meriset tren untuk Horor Urban Legend"));
    assert!(
        html.contains("Web search · berita &amp; forum")
            || html.contains("Web search · berita & forum")
    );
    assert!(html.contains(r#"data-pencil-id="NkwNL""#));

    let detail = request(&app, "GET", &format!("/produksi/{id}"), Some(&session), &[])
        .await
        .body;
    assert!(
        detail.contains(&format!(r#"href="/produksi/{id}/ide""#)),
        "{detail}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn choosing_an_idea_from_the_page_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (studio, id) = at_idea_gate(&test_db.url).await;
    let idea = studio.idea_gate(id).await.unwrap().unwrap().ideas[2].clone();

    let reply = request_json(
        &app,
        "/api/idea-gate/answer",
        &session,
        &json!({ "id": id.get(), "answer": { "Choose": { "idea": idea.id.get() } } }),
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.body, r#""Done""#);
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.idea, idea.title);
    assert_eq!(production.status, ProductionStatus::Running);
    assert_eq!(production.step, Step::Story);
    app.shutdown().await;
}

#[tokio::test]
async fn research_again_from_the_page_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (studio, id) = at_idea_gate(&test_db.url).await;

    let reply = request_json(
        &app,
        "/api/idea-gate/answer",
        &session,
        &json!({ "id": id.get(), "answer": { "ResearchAgain": { "guidance": "legenda kota" } } }),
    )
    .await;

    assert_eq!(reply.body, r#""Done""#, "{}", reply.body);
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.round, 2);
    assert_eq!(gate.guidance.as_deref(), Some("legenda kota"));
    app.shutdown().await;
}
