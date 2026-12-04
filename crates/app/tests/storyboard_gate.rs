//! The Storyboard Gate screen (S1-13 `f2QOiI`, S4-01 `TxMyE`) and the
//! Production files it plays and shows reach Studio. Gate behaviour itself is tested at the
//! Studio seam.

mod common;

use app::Config;
use common::{request, signed_in_cookie, start_serve_with};
use db::testing::TestDb;
use studio::{
    AssetStore, NicheSettings, ProductionId, ProductionStatus, StartProduction, Step, Studio,
    VisualKind,
};

/// The app (`serve` only) and a Studio sharing its database and files, with
/// a Dry Run waiting at the Storyboard Gate.
struct AtGate {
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

async fn at_gate() -> AtGate {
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
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    studio
        .approve_story(id)
        .await
        .expect("the Story Gate waits");
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Storyboard)
    );
    AtGate {
        app,
        studio,
        id,
        session,
        _files: DataDir(data_dir),
        _db: test_db,
    }
}

#[tokio::test]
async fn the_storyboard_gate_shows_a_tile_per_scene_and_the_decision_bar() {
    let gate = at_gate().await;
    let storyboard = gate.studio.storyboard(gate.id).await.unwrap().unwrap();

    let path = format!("/produksi/{}/storyboard", gate.id.get());
    let reply = request(&gate.app, "GET", &path, Some(&gate.session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="f2QOiI""#), "{html}");
    assert_eq!(
        html.matches(r#"data-pencil-id="Vi6YX""#).count(),
        storyboard.scenes.len()
    );
    assert_eq!(
        html.matches(r#"data-pencil-id="hE9BM""#).count(),
        storyboard.scenes.len()
    );
    for label in [
        "Menunggu review Storyboard",
        "Durasi suara",
        "Perkiraan biaya",
        "Sisa budget",
        "Motion Clip",
        "Jadikan Still",
        "Perkiraan biaya Produksi",
        "Setujui Storyboard",
        "Putar semua",
    ] {
        assert!(html.contains(label), "missing {label}");
    }
    let still = storyboard.scenes[0].still.clone().unwrap();
    assert!(html.contains(&format!("/media/produksi/{}/{still}", gate.id.get())));
    assert!(
        html.contains(r#"data-pencil-id="hjpn4""#),
        "the budget breakdown"
    );
    gate.app.shutdown().await;
}

#[tokio::test]
async fn switching_a_scenes_visual_kind_from_the_screen_reaches_studio() {
    let gate = at_gate().await;
    let scene = gate
        .studio
        .storyboard(gate.id)
        .await
        .unwrap()
        .unwrap()
        .scenes[1]
        .id;

    let reply = request(
        &gate.app,
        "POST",
        "/api/storyboard/visual-kind",
        Some(&gate.session),
        &[
            ("production", &gate.id.get().to_string()),
            ("scene", &scene.get().to_string()),
            ("motion", "false"),
        ],
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.contains("Accepted"), "{}", reply.body);
    let storyboard = gate.studio.storyboard(gate.id).await.unwrap().unwrap();
    assert_eq!(storyboard.scenes[1].visual_kind, VisualKind::AnimatedStill);
    let path = format!("/produksi/{}/storyboard", gate.id.get());
    let html = request(&gate.app, "GET", &path, Some(&gate.session), &[])
        .await
        .body;
    assert!(html.contains("Jadikan Motion"), "{html}");
    gate.app.shutdown().await;
}

#[tokio::test]
async fn the_detail_page_links_to_the_waiting_storyboard_gate() {
    let gate = at_gate().await;

    let path = format!("/produksi/{}", gate.id.get());
    let reply = request(&gate.app, "GET", &path, Some(&gate.session), &[]).await;

    assert!(
        reply
            .body
            .contains(&format!(r#"href="/produksi/{}/storyboard""#, gate.id.get())),
        "{}",
        reply.body
    );
    gate.app.shutdown().await;
}

#[tokio::test]
async fn recorded_production_files_are_served_to_the_operator_only() {
    let gate = at_gate().await;
    let storyboard = gate.studio.storyboard(gate.id).await.unwrap().unwrap();
    let id = gate.id.get();
    let still = format!(
        "/media/produksi/{id}/{}",
        storyboard.scenes[0].still.clone().unwrap()
    );
    let audio = format!(
        "/media/produksi/{id}/{}",
        storyboard.scenes[0].audio.clone().unwrap()
    );

    for path in [&still, &audio] {
        let reply = request(&gate.app, "GET", path, Some(&gate.session), &[]).await;
        assert_eq!(reply.status, 200, "{path}");
        assert!(!reply.body.is_empty());
    }
    let unknown = format!("/media/produksi/{id}/scene-1/../../secret.png");
    let reply = request(&gate.app, "GET", &unknown, Some(&gate.session), &[]).await;
    assert_eq!(reply.status, 404);
    let reply = request(&gate.app, "GET", &still, None, &[]).await;
    assert_eq!(reply.status, 303, "no session, no file");
    gate.app.shutdown().await;
}

#[tokio::test]
async fn regenerating_and_approving_from_the_screen_reach_studio() {
    let gate = at_gate().await;
    let scene = gate
        .studio
        .storyboard(gate.id)
        .await
        .unwrap()
        .unwrap()
        .scenes[0]
        .id;
    let id = gate.id.get().to_string();

    let reply = request(
        &gate.app,
        "POST",
        "/api/storyboard/regenerate",
        Some(&gate.session),
        &[
            ("production", &id),
            ("scene", &scene.get().to_string()),
            ("feedback", "Lebih gelap"),
        ],
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.contains("Accepted"), "{}", reply.body);
    let storyboard = gate.studio.storyboard(gate.id).await.unwrap().unwrap();
    assert!(storyboard.scenes[0].regenerating);
    assert_eq!(
        storyboard.scenes[0].feedback.as_deref(),
        Some("Lebih gelap")
    );

    // Not while the still is being made again.
    let reply = request(
        &gate.app,
        "POST",
        "/api/storyboard/approve",
        Some(&gate.session),
        &[("production", &id)],
    )
    .await;
    assert!(reply.body.contains("Regenerating"), "{}", reply.body);

    gate.studio.work_until_idle().await.unwrap();
    let reply = request(
        &gate.app,
        "POST",
        "/api/storyboard/approve",
        Some(&gate.session),
        &[("production", &id)],
    )
    .await;
    assert!(reply.body.contains("Accepted"), "{}", reply.body);
    let production = gate.studio.production(gate.id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Visuals);
    gate.app.shutdown().await;
}
