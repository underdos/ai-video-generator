//! Reopening a finished Production (S5-02 `u9D2y`) and the expired Final
//! Video (S5-03 `LQ34C`) reach Studio. What a reopen makes and charges is
//! tested at the Studio seam.

mod common;

use app::Config;
use common::{request, request_json, signed_in_cookie, start_serve_with};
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

async fn finished(retention: time::Duration) -> Finished {
    let test_db = TestDb::create().await;
    let mut config = Config::for_tests(&test_db.url);
    config.working_files_retention = retention;
    let data_dir = config.data_dir.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(data_dir.clone()))
        .with_working_files_retention(retention);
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
async fn the_reopen_screen_lists_the_changes_and_reopens_through_studio() {
    let done = finished(time::Duration::days(14)).await;
    let id = done.id.get();
    let options = done.studio.reopen_options(done.id).await.unwrap().unwrap();

    let final_page = request(
        &done.app,
        "GET",
        &format!("/produksi/{id}/final"),
        Some(&done.session),
        &[],
    )
    .await;
    assert!(
        final_page
            .body
            .contains(&format!(r#"href="/produksi/{id}/buka-ulang""#)),
        "{}",
        final_page.body
    );

    let reply = request(
        &done.app,
        "GET",
        &format!("/produksi/{id}/buka-ulang"),
        Some(&done.session),
        &[],
    )
    .await;
    assert_eq!(reply.status, 200);
    let html = reply.body;
    for label in [
        r#"data-pencil-id="u9D2y""#,
        r#"data-pencil-id="c16YJO""#,
        "Hanya bagian yang berubah yang dibuat &amp; ditagih ulang",
        "Apa yang ingin diubah?",
        "Ganti Background Music",
        "Ulangi visual Scene",
        "Edit satu Line",
        "Ubah gaya Captions",
        "Gabungkan ulang",
    ] {
        assert!(html.contains(label), "missing {label}: {html}");
    }
    assert!(html.contains(&options.lines[0].text), "{html}");

    let line = options.lines[0].id.get();
    let estimate = request_json(
        &done.app,
        "/api/reopen/estimate",
        &done.session,
        &serde_json::json!({
            "id": id,
            "form": {"music": false, "scene": null, "feedback": "", "line": line,
                     "text": "Lampunya selalu menyala.", "caption_style": "karaoke"}
        }),
    )
    .await;
    assert_eq!(estimate.status, 200, "{}", estimate.body);
    assert!(estimate.body.contains("Estimate"), "{}", estimate.body);

    let reply = request_json(
        &done.app,
        "/api/reopen",
        &done.session,
        &serde_json::json!({
            "id": id,
            "form": {"music": false, "scene": null, "feedback": "", "line": null,
                     "text": "", "caption_style": "karaoke"}
        }),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.contains("Reopened"), "{}", reply.body);
    let production = done.studio.production(done.id).await.unwrap().unwrap();
    assert_ne!(production.status, ProductionStatus::Done);
    done.app.shutdown().await;
}

#[tokio::test]
async fn an_expired_final_video_explains_why_it_cannot_be_reopened() {
    let done = finished(time::Duration::seconds(1)).await;
    let id = done.id.get();
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    done.studio.delete_expired_working_files().await.unwrap();

    let reply = request(
        &done.app,
        "GET",
        &format!("/produksi/{id}/final"),
        Some(&done.session),
        &[],
    )
    .await;
    assert_eq!(reply.status, 200);
    let html = reply.body;
    for label in [
        "Produksi ini tidak bisa dibuka ulang lagi",
        "Produksi baru dari Idea ini",
        "/produksi/baru?niche=",
        "Working Files dihapus",
        "tetap tersedia permanen",
    ] {
        assert!(html.contains(label), "missing {label}: {html}");
    }
    assert!(!html.contains(&format!(r#"href="/produksi/{id}/buka-ulang""#)));

    let reply = request(
        &done.app,
        "GET",
        &format!("/produksi/{id}/buka-ulang"),
        Some(&done.session),
        &[],
    )
    .await;
    assert!(
        reply
            .body
            .contains("Produksi ini tidak bisa dibuka ulang lagi"),
        "{}",
        reply.body
    );
    done.app.shutdown().await;
}
