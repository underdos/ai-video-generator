//! Seam 1: the Render step of a coded Production (spec #75, ticket #82). It
//! renders at 1080 px on the short side, or at 720 px after the last coded
//! Production rendered slower than 10x its duration; the ratio and the
//! resolution are stored on the Production. A Scene whose render fails is
//! tried once more, then Downgraded to a flagged Title Card, and the Final
//! Video is still made. Real Postgres, ffmpeg and Chromium (`CHROME_BIN`).

mod common;

use std::sync::atomic::{AtomicBool, Ordering};

use common::{short_niche, studio, work_through_gates, work_through_gates_until};
use compositor::Compositor;
use studio::{
    NicheId, NicheStyle, ProductionId, ProductionStatus, RenderSceneState, StartProduction, Step,
    Studio, VisualSource,
};

fn dry_run(niche: NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.".into(),
        format: None,
        video_budget: None,
        dry_run: true,
        narrator_voice: None,
    }
}

async fn coded_niche(studio: &Studio) -> NicheId {
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");
    niche
}

async fn activity(studio: &Studio, id: ProductionId) -> Vec<String> {
    studio
        .production_activity(id)
        .await
        .unwrap()
        .into_iter()
        .map(|entry| entry.message)
        .collect()
}

fn clip(assets: &std::path::Path, production: ProductionId, scene: i64) -> std::path::PathBuf {
    assets
        .join("productions")
        .join(production.get().to_string())
        .join(format!("coded/scene-{scene}.mp4"))
}

#[tokio::test]
async fn a_scene_whose_render_fails_twice_becomes_a_flagged_title_card_and_the_video_is_still_made()
{
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio.start_production(dry_run(niche)).await.unwrap();

    // Stop at the Coded Scenes gate and spoil Scene 2: it is not a Coded
    // Scene any more (no `seek`), so Chromium cannot render it, however
    // many times it is tried.
    work_through_gates_until(studio, id, Some(Step::Visuals)).await;
    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert!(gate.scenes.len() >= 2);
    let spoiled = &gate.scenes[1];
    let dir = harness
        .assets
        .path()
        .join("productions")
        .join(id.get().to_string());
    std::fs::write(
        dir.join(format!("coded/scene-{}.html", spoiled.id.get())),
        "<!doctype html><html><body>bukan Coded Scene</body></html>",
    )
    .unwrap();

    // While it renders, the Production page can see the frames go by.
    let done = AtomicBool::new(false);
    let mut watched_frames = false;
    let (_, ()) = tokio::join!(
        async {
            work_through_gates(studio, id).await;
            done.store(true, Ordering::SeqCst);
        },
        async {
            while !done.load(Ordering::SeqCst) {
                let status = studio.render_status(id).await.unwrap().expect("coded");
                watched_frames |= status.scenes.iter().any(|scene| {
                    matches!(scene.state, RenderSceneState::Rendering { frame, frames }
                        if frame > 0 && frame <= frames)
                });
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    );
    assert!(watched_frames, "the frame count of a render is visible");

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(production.final_video.is_some(), "the Final Video is made");

    // Scene 2 is a flagged Title Card with a clip; the others are untouched.
    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    for scene in &gate.scenes {
        assert_eq!(scene.title_card, scene.id == spoiled.id, "{scene:?}");
    }
    let compositor = Compositor::default();
    for scene in &gate.scenes {
        let probe = compositor
            .probe(&clip(harness.assets.path(), id, scene.id.get()))
            .await
            .unwrap();
        assert_eq!((probe.width, probe.height), (1080, 1920));
    }
    let log = activity(studio, id).await;
    assert!(
        log.iter()
            .any(|m| m.contains("Scene 2") && m.contains("dicoba lagi")),
        "the first failure is retried: {log:?}"
    );
    assert!(
        log.iter()
            .any(|m| m.contains("Scene 2") && m.contains("Title Card")),
        "the Downgrade is logged: {log:?}"
    );

    // The first coded Production renders at 1080 px; its ratio is stored.
    let status = studio.render_status(id).await.unwrap().expect("coded");
    assert_eq!(status.size, Some((1080, 1920)));
    assert_eq!(status.short_side, Some(1080));
    assert!(status.ratio.is_some_and(|ratio| ratio > 0.0), "{status:?}");
    assert_eq!(status.previous_ratio, None);
    assert!(!status.waiting);
    for scene in &status.scenes {
        match (&scene.state, scene.number) {
            (RenderSceneState::TitleCard, 2) => {}
            (RenderSceneState::Done { ratio }, number) if number != 2 => {
                assert!(*ratio > 0.0, "{scene:?}");
            }
            (state, number) => panic!("Scene {number} is {state:?}"),
        }
    }
}

#[tokio::test]
async fn after_a_slow_render_the_next_coded_production_renders_at_720() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;

    // The last coded Production rendered at 12x its duration.
    let earlier = studio.start_production(dry_run(niche)).await.unwrap();
    sqlx::query(
        "UPDATE productions SET status = 'cancelled', render_ratio = 12.0, \
         render_short_side = 1080 WHERE id = $1",
    )
    .bind(earlier.get())
    .execute(&harness.pool)
    .await
    .unwrap();

    let id = studio.start_production(dry_run(niche)).await.unwrap();
    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let status = studio.render_status(id).await.unwrap().expect("coded");
    assert_eq!(status.size, Some((720, 1280)));
    assert_eq!(status.short_side, Some(720));
    assert_eq!(status.previous_ratio, Some(12.0));
    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    let probe = Compositor::default()
        .probe(&clip(harness.assets.path(), id, gate.scenes[0].id.get()))
        .await
        .unwrap();
    assert_eq!((probe.width, probe.height), (720, 1280));
    // The Final Video is still the Format's full size.
    let video = Compositor::default()
        .probe(&production.final_video.expect("a Final Video"))
        .await
        .unwrap();
    assert_eq!((video.width, video.height), (1080, 1920));
}

#[tokio::test]
async fn a_generated_production_has_no_render_status() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(dry_run(niche)).await.unwrap();
    assert_eq!(studio.render_status(id).await.unwrap(), None);
}
