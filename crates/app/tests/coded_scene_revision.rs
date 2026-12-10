//! The Coded Scenes gate's Revision Panel from the browser (spec #75, #87,
//! S9-03 `nvr1N`): the page shows the panel, each Scene's Claude calls and
//! the Production's calls against its limit; revising, writing again and
//! making a Title Card reach Studio over the server functions, and the gate
//! cannot be approved while a Scene is being changed. The changes
//! themselves are tested at the Studio seam (`studio/tests/coded_revision.rs`).

mod common;

use common::{request, signed_in_cookie, start_serve};
use db::testing::TestDb;
use studio::{
    AssetStore, NicheSettings, NicheStyle, ProductionStatus, StartProduction, Step, Studio,
    VisualSource,
};

#[tokio::test]
async fn the_gate_page_has_the_revision_panel_and_its_actions_reach_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let assets = std::env::temp_dir().join(format!("coded-revision-{}", uuid::Uuid::new_v4()));
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(&assets));
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Rumah kosong di Menteng".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    loop {
        let production = studio.production(id).await.unwrap().unwrap();
        if (production.status, production.step) == (ProductionStatus::Waiting, Step::Visuals) {
            break;
        }
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Story) => studio.approve_story(id).await.unwrap(),
            (ProductionStatus::Waiting, Step::Storyboard) => {
                studio.approve_storyboard(id).await.unwrap();
            }
            _ => assert!(studio.work_once().await.unwrap(), "{production:?}"),
        }
    }
    let path = format!("/produksi/{}/coded", id.get());
    let production = id.get().to_string();
    let scenes = studio.coded_scenes_gate(id).await.unwrap().unwrap().scenes;
    let (first, second) = (
        scenes[0].id.get().to_string(),
        scenes[1].id.get().to_string(),
    );

    // The panel, with the Scene's calls and the hint about the limit.
    let page = request(&app, "GET", &path, Some(&session), &[]).await.body;
    assert!(page.contains(r#"data-pencil-id="nvr1N""#), "{page}");
    assert!(page.contains("Revisi Scene 1"), "{page}");
    assert!(page.contains("Kirim revisi"), "{page}");
    assert!(page.contains("Tulis ulang dari Brief"), "{page}");
    assert!(page.contains("Jadikan Title Card"), "{page}");
    assert!(page.contains("Panggilan Claude"), "{page}");
    assert!(page.contains("1 panggilan"), "{page}");
    assert!(page.contains("tidak dihitung ke batas"), "{page}");

    // An empty instruction is refused; a real one is taken.
    let reply = request(
        &app,
        "POST",
        "/api/coded-scenes/revise",
        Some(&session),
        &[
            ("production", &production),
            ("scene", &first),
            ("instruction", "  "),
        ],
    )
    .await;
    assert!(reply.body.contains("EmptyInstruction"), "{}", reply.body);
    let reply = request(
        &app,
        "POST",
        "/api/coded-scenes/revise",
        Some(&session),
        &[
            ("production", &production),
            ("scene", &first),
            ("instruction", "kamera lebih pelan"),
        ],
    )
    .await;
    assert!(reply.body.contains("Accepted"), "{}", reply.body);

    // While it runs: the row says so, the other actions and approving wait.
    let page = request(&app, "GET", &path, Some(&session), &[]).await.body;
    assert!(page.contains("Dikerjakan"), "{page}");
    assert!(page.contains("kamera lebih pelan"), "{page}");
    for endpoint in ["regenerate", "title-card"] {
        let reply = request(
            &app,
            "POST",
            &format!("/api/coded-scenes/{endpoint}"),
            Some(&session),
            &[("production", &production), ("scene", &second)],
        )
        .await;
        assert!(reply.body.contains("Revising"), "{}", reply.body);
    }
    let reply = request(
        &app,
        "POST",
        "/api/coded-scenes/approve",
        Some(&session),
        &[("production", &production)],
    )
    .await;
    assert!(reply.body.contains("Revising"), "{}", reply.body);

    // Done: the history has the instruction and the verdict.
    studio.work_until_idle().await.unwrap();
    let page = request(&app, "GET", &path, Some(&session), &[]).await.body;
    assert!(page.contains("Siap · direvisi"), "{page}");
    assert!(page.contains("kamera lebih pelan"), "{page}");
    assert!(page.contains("Riwayat"), "{page}");
    assert!(page.contains("Lolos"), "{page}");

    // Make a Title Card of the second Scene.
    let reply = request(
        &app,
        "POST",
        "/api/coded-scenes/title-card",
        Some(&session),
        &[("production", &production), ("scene", &second)],
    )
    .await;
    assert!(reply.body.contains("Accepted"), "{}", reply.body);
    studio.work_until_idle().await.unwrap();
    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert!(gate.scenes[1].title_card);
    let page = request(&app, "GET", &path, Some(&session), &[]).await.body;
    assert!(page.contains("Dibuat Title Card oleh Operator"), "{page}");

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
}
