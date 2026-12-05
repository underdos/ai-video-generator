//! The Final Video & Publish Kit screen (S1-17 `Pd2Ph`) and its downloads
//! reach Studio. What is delivered is tested at the Studio seam.

mod common;

use app::Config;
use common::{request, signed_in_cookie, start_serve_with};
use db::testing::TestDb;
use studio::{
    AssetStore, NicheSettings, ProductionId, ProductionStatus, StartProduction, Step, Studio,
};

/// The app (`serve` only) and a Studio sharing its database and files, with
/// a finished Dry Run.
struct Finished {
    app: app::Running,
    studio: Studio,
    id: ProductionId,
    session: String,
    _files: DataDir,
    _db: TestDb,
}

/// The app's data directory, removed on drop.
struct DataDir(std::path::PathBuf);

impl Drop for DataDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn finished() -> Finished {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let data_dir = config.data_dir.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(data_dir.clone()));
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
    loop {
        studio.work_until_idle().await.unwrap();
        let production = studio.production(id).await.unwrap().unwrap();
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Story) => studio.approve_story(id).await.unwrap(),
            (ProductionStatus::Waiting, Step::Storyboard) => {
                studio.approve_storyboard(id).await.unwrap()
            }
            (ProductionStatus::Done, _) => break,
            other => panic!("the Dry Run stopped at {other:?}"),
        }
    }
    Finished {
        app,
        studio,
        id,
        session,
        _files: DataDir(data_dir),
        _db: test_db,
    }
}

#[tokio::test]
async fn the_final_video_screen_shows_the_player_publish_kit_downloads_and_costs() {
    let done = finished().await;
    let delivered = done.studio.final_video(done.id).await.unwrap().unwrap();
    let id = done.id.get();

    let path = format!("/produksi/{id}/final");
    let reply = request(&done.app, "GET", &path, Some(&done.session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="Pd2Ph""#), "{html}");
    assert!(html.contains(r#"data-pencil-id="eCuax""#), "{html}");
    assert_eq!(
        html.matches(r#"aria-label="Thumbnail "#).count(),
        delivered.publish_kit.thumbnails.len()
    );
    for tag in &delivered.publish_kit.hashtags {
        assert!(html.contains(&format!("#{tag}")), "missing #{tag}");
    }
    for label in [
        "Final Video siap",
        "1080×1920",
        "Publish Kit",
        "Salin semua",
        "JUDUL",
        "DESKRIPSI",
        "HASHTAG",
        "THUMBNAIL",
        "Jangan lupa label konten AI",
        "Altered or synthetic content",
        "Unduh MP4",
        "Final Video.mp4",
        "Publish Kit.txt",
        "Total biaya",
        "Working Files disimpan sampai",
        "(14 hari)",
    ] {
        assert!(html.contains(label), "missing {label}");
    }
    for key in [
        &delivered.video.key,
        &delivered.publish_kit.file.key,
        &delivered.publish_kit.thumbnail().file.key,
    ] {
        assert!(
            html.contains(&format!("/media/produksi/{id}/{key}")),
            "no link to {key}"
        );
    }
    done.app.shutdown().await;
}

#[tokio::test]
async fn the_publish_kit_downloads_as_text() {
    let done = finished().await;
    let delivered = done.studio.final_video(done.id).await.unwrap().unwrap();
    let path = format!(
        "/media/produksi/{}/{}",
        done.id.get(),
        delivered.publish_kit.file.key
    );

    let reply = request(&done.app, "GET", &path, Some(&done.session), &[]).await;

    assert_eq!(reply.status, 200);
    assert!(reply.body.contains(&delivered.publish_kit.title));
    assert!(reply.body.contains("AI-generated"));
    done.app.shutdown().await;
}

#[tokio::test]
async fn choosing_a_thumbnail_from_the_screen_reaches_studio() {
    let done = finished().await;
    let delivered = done.studio.final_video(done.id).await.unwrap().unwrap();
    let last = delivered
        .publish_kit
        .thumbnails
        .last()
        .unwrap()
        .file
        .key
        .clone();
    let id = done.id.get().to_string();

    let reply = request(
        &done.app,
        "POST",
        "/api/final-video/thumbnail",
        Some(&done.session),
        &[("id", &id), ("key", &last)],
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.body.trim(), "true");
    let delivered = done.studio.final_video(done.id).await.unwrap().unwrap();
    assert_eq!(delivered.publish_kit.thumbnail().file.key, last);
    done.app.shutdown().await;
}

#[tokio::test]
async fn the_detail_page_of_a_finished_production_links_to_its_final_video() {
    let done = finished().await;

    let path = format!("/produksi/{}", done.id.get());
    let reply = request(&done.app, "GET", &path, Some(&done.session), &[]).await;

    assert!(
        reply
            .body
            .contains(&format!(r#"href="/produksi/{}/final""#, done.id.get())),
        "{}",
        reply.body
    );
    done.app.shutdown().await;
}
