//! The Productions dashboard (S1-09 `IJKVE`), the Dry Run banner (S1-15
//! `OgKVQ`), and live updates reach Studio. What they show is tested at the
//! Studio seam.

mod common;

use std::time::Duration;

use common::{request, signed_in_cookie, start_serve};
use db::testing::TestDb;
use studio::{NicheSettings, StartProduction, Studio};

async fn studio(url: &str) -> Studio {
    Studio::new(db::connect(url).await.expect("connect"))
}

async fn niche(studio: &Studio) -> studio::NicheId {
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    studio
        .create_niche(settings)
        .await
        .expect("Niche is created")
}

fn dry_run(niche: studio::NicheId, idea: &str) -> StartProduction {
    StartProduction {
        niche,
        idea: idea.into(),
        format: None,
        video_budget: None,
        dry_run: true,
        narrator_voice: None,
    }
}

#[tokio::test]
async fn the_dashboard_lists_productions_under_the_stat_tiles() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let niche = niche(&studio).await;
    for idea in [
        "Bus hantu jurusan Bekasi",
        "Rumah kosong di Menteng",
        "Penunggu Jembatan Ancol",
    ] {
        studio.start_production(dry_run(niche, idea)).await.unwrap();
    }

    let reply = request(&app, "GET", "/", Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="IJKVE""#), "{html}");
    assert_eq!(html.matches(r#"data-pencil-id="lS8P0""#).count(), 4);
    assert_eq!(html.matches(r#"data-pencil-id="BWq1Y""#).count(), 3);
    assert!(html.contains("Penunggu Jembatan Ancol"));
    // Two run; the third waits in line.
    assert_eq!(html.matches("Berjalan · Dry Run").count(), 2);
    assert!(html.contains("Antre · Dry Run"));
    assert!(html.contains("Semua · 3"));
    assert!(html.contains("Berjalan · 3"));
    app.shutdown().await;
}

#[tokio::test]
async fn a_dry_run_shows_its_banner_on_the_detail_page() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let niche = niche(&studio).await;
    let id = studio
        .start_production(dry_run(niche, "Bangun pagi tanpa alarm"))
        .await
        .unwrap();

    let path = format!("/produksi/{}", id.get());
    let reply = request(&app, "GET", &path, Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    assert!(
        reply
            .body
            .contains("Dry Run — semua provider memakai stand-in"),
        "{}",
        reply.body
    );
    app.shutdown().await;
}

#[tokio::test]
async fn production_changes_stream_live_to_a_signed_in_browser() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let niche = niche(&studio).await;
    let url = format!(
        "http://{}{}",
        app.http_addr().unwrap(),
        web::live::LIVE_PATH
    );
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();

    let anonymous = client.get(&url).send().await.unwrap();
    assert_eq!(anonymous.status(), 303);

    let mut events = client
        .get(&url)
        .header("cookie", &session)
        .send()
        .await
        .unwrap();
    assert_eq!(events.status(), 200);
    assert_eq!(
        events.headers()["content-type"].to_str().unwrap(),
        "text/event-stream"
    );
    let id = studio
        .start_production(dry_run(niche, "Kuntilanak di pohon beringin"))
        .await
        .unwrap();

    let expected = format!("event: production\ndata: {}\n", id.get());
    let mut received = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !received.contains(&expected) {
        let chunk = tokio::time::timeout_at(deadline, events.chunk())
            .await
            .expect("an event in time")
            .unwrap()
            .expect("the stream stays open");
        received.push_str(&String::from_utf8_lossy(&chunk));
    }
    drop(events);
    app.shutdown().await;
}
