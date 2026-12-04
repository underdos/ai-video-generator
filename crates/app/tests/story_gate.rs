//! The Story Gate screens (S1-11 `gycBB`, S1-12 `YdxI8`) reach Studio. The
//! gate's behaviour itself is tested at the Studio seam.

mod common;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use serde_json::json;
use studio::{NicheSettings, ProductionId, ProductionStatus, StartProduction, Step, Studio};

/// A Dry Run written up to its Story Gate by a worker in the test.
async fn at_story_gate(url: &str) -> (Studio, ProductionId) {
    let studio = Studio::new(db::connect(url).await.expect("connect"));
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run: true,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    (studio, id)
}

#[tokio::test]
async fn the_story_gate_shows_the_scenes_checks_and_decision() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (studio, id) = at_story_gate(&test_db.url).await;
    let review = studio.story_review(id).await.unwrap().unwrap();

    let path = format!("/produksi/{}/story", id.get());
    let reply = request(&app, "GET", &path, Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="gycBB""#), "{html}");
    assert_eq!(
        html.matches(r#"data-pencil-id="VCyoo""#).count(),
        review.scenes.len()
    );
    assert!(html.contains(r#"data-pencil-id="CCkM8""#));
    assert!(html.contains(&review.scenes[0].visual_description));
    assert!(
        html.contains("Setujui &amp; lanjut ke Suara")
            || html.contains("Setujui & lanjut ke Suara")
    );
    assert!(html.contains("Pemeriksaan otomatis"));
    assert!(html.contains("Word Budget"));
    assert!(html.contains("Hook · Build · Payoff · CTA"));
    assert!(html.contains("Tidak ada pelanggaran"));
    app.shutdown().await;
}

#[tokio::test]
async fn the_production_detail_links_to_the_waiting_story_gate() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (_studio, id) = at_story_gate(&test_db.url).await;

    let path = format!("/produksi/{}", id.get());
    let reply = request(&app, "GET", &path, Some(&session), &[]).await;

    assert!(
        reply
            .body
            .contains(&format!(r#"href="/produksi/{}/story""#, id.get())),
        "{}",
        reply.body
    );
    app.shutdown().await;
}

#[tokio::test]
async fn approving_from_the_page_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (studio, id) = at_story_gate(&test_db.url).await;

    let reply = request_json(
        &app,
        "/api/story-gate/answer",
        &session,
        &json!({ "id": id.get(), "answer": "Approve" }),
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.body, r#""Done""#);
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Running);
    assert_eq!(production.step, Step::Voices);
    app.shutdown().await;
}

#[tokio::test]
async fn a_revision_from_the_page_shows_it_in_progress() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (_studio, id) = at_story_gate(&test_db.url).await;

    let reply = request_json(
        &app,
        "/api/story-gate/answer",
        &session,
        &json!({ "id": id.get(), "answer": { "Revise": { "feedback": "Hook-nya kurang nendang" } } }),
    )
    .await;
    assert_eq!(reply.body, r#""Done""#, "{}", reply.body);

    let path = format!("/produksi/{}/story", id.get());
    let html = request(&app, "GET", &path, Some(&session), &[]).await.body;
    assert!(html.contains(r#"data-pencil-id="YdxI8""#), "{html}");
    assert!(html.contains("Revisi #1 berjalan"));
    assert!(html.contains("Hook-nya kurang nendang"));
    assert!(html.contains(r#"data-pencil-id="NkwNL""#));
    app.shutdown().await;
}
