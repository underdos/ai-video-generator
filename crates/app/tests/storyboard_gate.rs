//! The Storyboard Gate screen (S1-13 `f2QOiI`, S3-03 `Tyvml`, S4-01 `TxMyE`) and the
//! Production files it plays and shows reach Studio. Gate behaviour itself is tested at the
//! Studio seam.

mod common;

use app::Config;
use common::{request, request_json, signed_in_cookie, start_serve_with};
use db::testing::TestDb;
use std::sync::Arc;

use providers::Providers;
use providers::stand_in::StandInWriter;
use studio::{
    AssetStore, CharacterSettings, CharacterVoice, NicheSettings, ProductionId, ProductionStatus,
    ReferenceKind, StartProduction, Step, Studio, VisualKind,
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
    at_gate_with(None, false).await
}

/// [`at_gate`], or with `characters` a real Production on stand-in
/// providers whose Story's Lines are spoken by the Narrator, the Recurring
/// Character Mbah Sarmi, and the new Character Penumpang.
async fn at_gate_with(characters: Option<StandInWriter>, coded: bool) -> AtGate {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let data_dir = config.data_dir.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let dry_run = characters.is_none();
    let mut studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(data_dir.clone()));
    if let Some(writer) = &characters {
        writer.set_speakers(vec![
            None,
            Some("Mbah Sarmi".into()),
            Some("Penumpang".into()),
        ]);
        studio = studio.with_providers(Providers {
            writer: Arc::new(writer.clone()),
            ..Providers::stand_ins()
        });
    }
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
    if coded {
        studio
            .edit_niche_style(
                niche,
                studio::NicheStyle {
                    visual_source: studio::VisualSource::Coded,
                    ..studio::NicheStyle::default()
                },
            )
            .await
            .unwrap();
    }
    if characters.is_some() {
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
    }
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run,
            narrator_voice: None,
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

#[tokio::test]
async fn the_character_references_strip_shows_locked_recurring_and_regenerable_new_references() {
    let gate = at_gate_with(Some(StandInWriter::new()), false).await;
    let storyboard = gate.studio.storyboard(gate.id).await.unwrap().unwrap();
    let id = gate.id.get();

    let path = format!("/produksi/{id}/storyboard");
    let html = request(&gate.app, "GET", &path, Some(&gate.session), &[])
        .await
        .body;

    assert!(html.contains(r#"data-pencil-id="DI74m""#), "{html}");
    for label in [
        "Character References",
        "Mbah Sarmi",
        "Recurring · terkunci",
        "Penumpang",
        "Baru · bisa diulang",
        "Ulangi referensi",
    ] {
        assert!(html.contains(label), "missing {label}");
    }
    let penumpang = storyboard
        .characters
        .iter()
        .find(|character| character.name == "Penumpang")
        .unwrap();
    let key = penumpang.reference.clone().unwrap();
    assert!(
        html.contains(&format!("/media/produksi/{id}/{key}")),
        "{html}"
    );
    let ReferenceKind::New(character) = penumpang.kind else {
        panic!("Penumpang is new");
    };

    let reply = request(
        &gate.app,
        "POST",
        "/api/storyboard/reference",
        Some(&gate.session),
        &[
            ("production", &id.to_string()),
            ("character", &character.get().to_string()),
        ],
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.contains("Accepted"), "{}", reply.body);
    let storyboard = gate.studio.storyboard(gate.id).await.unwrap().unwrap();
    assert!(
        storyboard
            .characters
            .iter()
            .any(|character| character.name == "Penumpang" && character.regenerating)
    );
    gate.app.shutdown().await;
}

#[tokio::test]
async fn a_coded_storyboard_gate_shows_a_brief_card_per_scene_and_the_coded_pipeline_strip() {
    let gate = at_gate_with(None, true).await;
    let storyboard = gate.studio.storyboard(gate.id).await.unwrap().unwrap();

    let path = format!("/produksi/{}/storyboard", gate.id.get());
    let reply = request(&gate.app, "GET", &path, Some(&gate.session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    // S9-02: the screen, its decision bar and one Brief card per Scene.
    assert!(html.contains(r#"data-pencil-id="Ymg6C""#), "{html}");
    assert!(html.contains(r#"data-pencil-id="jIXsW""#));
    assert_eq!(
        html.matches(r#"data-pencil-id="Q300vc""#).count(),
        storyboard.scenes.len()
    );
    assert_eq!(
        html.matches(r#"data-pencil-id="Vi6YX""#).count(),
        0,
        "no stills"
    );
    for text in [
        "Menunggu review Scene Brief",
        "Tulis ulang semua Brief",
        "Setujui Storyboard",
        "Malam Tosca",
        "Coded Scenes",
        "Render",
        "Teks di layar",
    ] {
        assert!(html.contains(text), "{text} missing from {html}");
    }
    let brief = storyboard.scenes[0].brief.as_ref().unwrap();
    assert!(html.contains(&brief.idea), "the Brief's idea is shown");
    gate.app.shutdown().await;
}

#[tokio::test]
async fn editing_and_rewriting_briefs_from_the_screen_reach_studio() {
    let gate = at_gate_with(None, true).await;
    let scene = gate
        .studio
        .storyboard(gate.id)
        .await
        .unwrap()
        .unwrap()
        .scenes[0]
        .id;
    let id = gate.id.get();

    let reply = request_json(
        &gate.app,
        "/api/storyboard/brief",
        &gate.session,
        &serde_json::json!({
            "production": id,
            "scene": scene.get(),
            "idea": "Kristal biru berputar",
            "blocks": ["JALAN 10 MENIT", "HASIL BESAR"],
        }),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.contains("Accepted"), "{}", reply.body);
    let brief = gate
        .studio
        .storyboard(gate.id)
        .await
        .unwrap()
        .unwrap()
        .scenes[0]
        .brief
        .clone()
        .unwrap();
    assert_eq!(brief.idea, "Kristal biru berputar");
    assert_eq!(brief.blocks, ["JALAN 10 MENIT", "HASIL BESAR"]);

    // Seven words in a block break the Scene Kit's limit.
    let reply = request_json(
        &gate.app,
        "/api/storyboard/brief",
        &gate.session,
        &serde_json::json!({
            "production": id,
            "scene": scene.get(),
            "idea": "Ide",
            "blocks": ["satu dua tiga empat lima enam tujuh"],
        }),
    )
    .await;
    assert!(reply.body.contains("BriefInvalid"), "{}", reply.body);

    let reply = request(
        &gate.app,
        "POST",
        "/api/storyboard/rewrite-briefs",
        Some(&gate.session),
        &[("production", &id.to_string())],
    )
    .await;
    assert!(reply.body.contains("Accepted"), "{}", reply.body);
    assert!(
        gate.studio
            .storyboard(gate.id)
            .await
            .unwrap()
            .unwrap()
            .briefs_rewriting
    );
    let path = format!("/produksi/{id}/storyboard");
    let page = request(&gate.app, "GET", &path, Some(&gate.session), &[]).await;
    assert!(
        page.body.contains("Claude menulis ulang semua Brief"),
        "{}",
        page.body
    );
    gate.app.shutdown().await;
}
