//! The *Cadangan Ide* page (S2-03 `wkXmQ`) and its *Produksi* / *Buang*
//! actions reach Studio. What the Idea Backlog does is tested at the Studio
//! seam.

mod common;

use common::{request, signed_in_cookie, start_serve};
use db::testing::TestDb;
use studio::{BacklogIdea, NicheSettings, StartResearch, Studio};

/// A Dry Run researched in a new Niche and its top Idea chosen, so the
/// other Ideas wait in the Idea Backlog.
async fn shelved(url: &str) -> (Studio, Vec<BacklogIdea>) {
    let studio = Studio::new(db::connect(url).await.expect("connect"));
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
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
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    studio.choose_idea(id, gate.ideas[0].id).await.unwrap();
    let backlog = studio.idea_backlog(None).await.unwrap();
    (studio, backlog)
}

#[tokio::test]
async fn the_backlog_page_lists_the_unchosen_ideas_with_their_expiry() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (_studio, backlog) = shelved(&test_db.url).await;

    let reply = request(&app, "GET", "/cadangan-ide", Some(&session), &[]).await;

    app.shutdown().await;
    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="wkXmQ""#), "{html}");
    assert_eq!(backlog.len(), 4);
    assert_eq!(html.matches(r#"data-pencil-id="P0VVWi""#).count(), 4);
    assert!(html.contains(&backlog[0].title), "{html}");
    assert!(html.contains("Horor Urban Legend"), "{html}");
    assert!(html.contains("7 hari lagi"), "{html}");
    assert!(
        html.contains("4 Idea aktif · 0 kedaluwarsa minggu ini"),
        "{html}"
    );
    assert!(html.contains("Riset Sekarang"), "{html}");
}

#[tokio::test]
async fn produce_and_discard_reach_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let (studio, backlog) = shelved(&test_db.url).await;
    let produced = backlog[0].id.get().to_string();
    let discarded = backlog[1].id.get().to_string();

    let started = request(
        &app,
        "POST",
        "/api/idea-backlog/produce",
        Some(&session),
        &[("id", &produced)],
    )
    .await;
    let thrown = request(
        &app,
        "POST",
        "/api/idea-backlog/discard",
        Some(&session),
        &[("id", &discarded)],
    )
    .await;
    let again = request(
        &app,
        "POST",
        "/api/idea-backlog/discard",
        Some(&session),
        &[("id", &discarded)],
    )
    .await;
    let left = studio.idea_backlog(None).await.unwrap();

    app.shutdown().await;
    assert_eq!(started.status, 200, "{}", started.body);
    assert!(started.body.contains("Started"), "{}", started.body);
    assert_eq!(thrown.body, r#""Discarded""#);
    assert_eq!(again.body, r#""Gone""#);
    assert_eq!(left.len(), 2);
}
