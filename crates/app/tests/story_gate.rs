//! The Story Gate screens (S1-11 `gycBB`, S1-12 `YdxI8`, S3-02 `TrwIz`)
//! reach Studio. The gate's behaviour itself is tested at the Studio seam.

mod common;

use std::sync::Arc;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use providers::Providers;
use providers::stand_in::{STAND_IN_DELIVERY, StandInWriter};
use serde_json::json;
use studio::{
    AssetStore, CharacterSettings, CharacterVoice, NicheSettings, ProductionId, ProductionStatus,
    StartProduction, Step, Studio,
};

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
            narrator_voice: None,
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
    // Each Line's delivery note, in its slot.
    assert!(html.contains(r#"data-pencil-id="X5mQGO""#));
    assert!(html.contains(STAND_IN_DELIVERY), "{html}");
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
async fn a_dialogue_story_shows_its_cast_with_voices() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let writer = StandInWriter::new();
    writer.set_speakers(vec![
        None,
        Some("Mbah Sarmi".into()),
        Some("Penumpang".into()),
    ]);
    // Files (the Recurring Character's reference) go to a fresh temp dir.
    let data_dir = app::Config::for_tests(&test_db.url).data_dir;
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(data_dir.clone()))
        .with_providers(Providers {
            writer: Arc::new(writer),
            ..Providers::stand_ins()
        });
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
    studio
        .create_recurring_character(
            niche,
            CharacterSettings {
                name: "Mbah Sarmi".into(),
                look: "Nenek Jawa 70-an, kebaya cokelat pudar.".into(),
                role: String::new(),
                voice: Some(CharacterVoice {
                    id: "voice-ratna".into(),
                    name: "Ratna".into(),
                }),
            },
        )
        .await
        .unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Bus hantu jurusan Bekasi".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();

    let path = format!("/produksi/{}/story", id.get());
    let reply = request(&app, "GET", &path, Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="TrwIz""#), "{html}");
    assert!(html.contains(r#"data-pencil-id="O3b0p""#), "{html}");
    assert!(html.contains("Pemeran"));
    assert!(html.contains("Recurring Character"));
    assert!(html.contains("Character baru · Story ini"));
    assert!(html.contains("Ratna"));
    assert!(html.contains("3 suara"), "Narrator, Mbah Sarmi, Penumpang");
    app.shutdown().await;
    let _ = std::fs::remove_dir_all(data_dir);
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
    // Without Recorded Lines, the Recording step goes on by itself.
    assert_eq!(production.step, Step::Recording);
    app.shutdown().await;
}

#[tokio::test]
async fn editing_a_delivery_note_from_the_page_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (studio, id) = at_story_gate(&test_db.url).await;
    let review = studio.story_review(id).await.unwrap().unwrap();
    let scenes: Vec<_> = review
        .scenes
        .iter()
        .map(|scene| {
            json!({
                "id": scene.id.get(),
                "visual_description": scene.visual_description,
                "lines": scene.lines.iter().enumerate().map(|(index, line)| json!({
                    "id": line.id.get(),
                    "text": line.text,
                    "delivery": if index == 0 { "Tegang, napas tertahan." } else { "" },
                })).collect::<Vec<_>>(),
            })
        })
        .collect();

    let reply = request_json(
        &app,
        "/api/story-gate/answer",
        &session,
        &json!({ "id": id.get(), "answer": { "Edit": { "scenes": scenes } } }),
    )
    .await;

    assert_eq!(reply.body, r#""Done""#, "{}", reply.body);
    let after = studio.story_review(id).await.unwrap().unwrap();
    assert_eq!(
        after.scenes[0].lines[0].delivery.as_deref(),
        Some("Tegang, napas tertahan.")
    );
    assert_eq!(
        after.scenes[0]
            .lines
            .get(1)
            .and_then(|l| l.delivery.clone()),
        None
    );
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
