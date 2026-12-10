//! The Production page shows each Coded Scene's state while Claude writes,
//! checks and fixes it, and why a Scene became a Title Card (spec #75, #84,
//! US 26). The loop itself is tested at the Studio seam
//! (`studio/tests/coded_claude.rs`); this checks what the page says.

mod common;

use std::sync::Arc;

use common::{request, signed_in_cookie, start_serve};
use db::testing::TestDb;
use providers::Providers;
use providers::stand_in::StandInQuality;
use studio::{
    AssetStore, NicheSettings, NicheStyle, ProductionStatus, StartProduction, Step, StepState,
    Studio, VisualSource,
};

#[tokio::test]
async fn the_detail_page_lists_each_coded_scene_with_its_state_and_a_title_cards_reason() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    // The first Scene fails its check three times: two fixes, then a Title Card.
    let quality = StandInQuality::new();
    quality.find_defects_next(3, &["teks terpotong"]);
    let assets = std::env::temp_dir().join(format!("coded-states-{}", uuid::Uuid::new_v4()));
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(&assets))
        .with_providers(Providers {
            quality: Arc::new(quality),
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
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    loop {
        let production = studio.production(id).await.unwrap().unwrap();
        let visuals_done = production
            .steps
            .iter()
            .any(|s| s.step == Step::Visuals && s.state == StepState::Done);
        if visuals_done {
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
    let path = format!("/produksi/{}", id.get());

    let page = request(&app, "GET", &path, Some(&session), &[]).await.body;

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert!(page.contains("Coded Scene"), "{page}");
    assert!(page.contains(r#"data-coded-scene="1""#), "{page}");
    assert!(page.contains("Title Card"), "{page}");
    assert!(page.contains("teks terpotong"), "{page}");
    assert!(page.contains("6 panggilan Claude"), "{page}");
    assert!(page.contains("Siap"), "{page}");
    assert!(page.contains("2 panggilan Claude"), "{page}");
    assert!(
        !page.contains("Quality Check per Scene"),
        "a coded Production has no generated-visual Quality Check card"
    );
}
