//! Seam 1: a coded Niche's Production (spec #75, ticket #78): the Storyboard
//! writes a Scene Brief per Scene, Visuals writes each Coded Scene from a
//! Scene Kit template and renders a 480p preview, Render renders each Scene
//! at full resolution in headless Chromium (`CHROME_BIN`, see ENV.md), and
//! Assembly joins the clips under Captions. Nothing is paid for.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use common::{short_niche, studio, studio_with};
use compositor::Compositor;
use db::testing::TestDb;
use providers::Providers;
use providers::stand_in::Unavailable;
use studio::coded_look::{self, CodedLook};
use studio::{
    Capability, Cost, NicheId, NicheStyle, NicheStyleProblem, ProductionId, ProductionStatus,
    SaveNicheStyleError, StartProduction, Step, StepState, Studio, VisualSource,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn dry_run(niche: NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run: true,
        narrator_voice: None,
    }
}

async fn set_source(studio: &Studio, niche: NicheId, source: VisualSource) {
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: source,
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");
}

async fn coded_niche(studio: &Studio) -> NicheId {
    let niche = short_niche(studio).await;
    set_source(studio, niche, VisualSource::Coded).await;
    niche
}

/// The files below `dir`, relative and sorted.
fn files_below(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, files: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, base, files);
            } else {
                let relative = path.strip_prefix(base).unwrap();
                files.push(relative.to_string_lossy().into_owned());
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    files
}

fn production_dir(assets: &Path, id: ProductionId) -> PathBuf {
    assets.join("productions").join(id.get().to_string())
}

/// Near-white pixels in the band of the frame at `at` seconds where Captions
/// are burned in (the 27% above the bottom edge), below the words a Coded
/// Scene puts in the upper part of the frame.
fn caption_pixels(video: &Path, at: f64) -> usize {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-loglevel", "error", "-y"])
        .args(["-ss", &format!("{at:.3}"), "-i"])
        .arg(video)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=270:480,crop=270:72:0:290",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .output()
        .expect("ffmpeg runs");
    assert!(output.status.success(), "ffmpeg failed");
    output
        .stdout
        .chunks(3)
        .filter(|pixel| pixel.iter().all(|channel| *channel > 200))
        .count()
}

fn assert_seconds(actual: Duration, target: Duration, tolerance: f64, what: &str) {
    let (actual, target) = (actual.as_secs_f64(), target.as_secs_f64());
    assert!(
        (actual - target).abs() <= tolerance,
        "{what}: {actual:.2}s is not {target:.2}s ± {tolerance}s"
    );
}

#[tokio::test]
async fn a_coded_dry_run_goes_through_every_step_to_a_playable_final_video() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;

    let id = studio.start_production(dry_run(niche)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let steps: Vec<Step> = production.steps.iter().map(|s| s.step).collect();
    assert_eq!(steps, Step::ALL);
    let position = |step| steps.iter().position(|each| *each == step).unwrap();
    assert_eq!(position(Step::Render), position(Step::Visuals) + 1);
    assert!(
        production.steps.iter().all(|s| s.state == StepState::Done),
        "{:?}",
        production.steps
    );

    // Each Scene: a stored Scene Brief, a 480p preview and a full-resolution
    // clip of the Scene's length; and no still.
    let storyboard = studio.storyboard(id).await.unwrap().expect("a Storyboard");
    assert!(storyboard.scenes.len() >= 2, "{:?}", storyboard.scenes);
    let compositor = Compositor::default();
    let dir = production_dir(harness.assets.path(), id);
    for scene in &storyboard.scenes {
        let brief = scene.brief.as_ref().expect("a Scene Brief");
        assert!(!brief.idea.is_empty());
        assert!(!brief.blocks.is_empty());
        assert!(
            brief
                .blocks
                .iter()
                .all(|block| block.split_whitespace().count() <= 6),
            "{brief:?}"
        );
        assert_eq!(scene.still, None, "a coded Niche draws no stills");

        let key = scene.id.get();
        assert!(dir.join(format!("coded/scene-{key}.html")).is_file());
        let preview = compositor
            .probe(&dir.join(format!("coded/scene-{key}.preview.mp4")))
            .await
            .unwrap();
        assert_eq!((preview.width, preview.height), (480, 854));
        assert_seconds(preview.duration, scene.duration, 0.1, "preview");
        let clip = compositor
            .probe(&dir.join(format!("coded/scene-{key}.mp4")))
            .await
            .unwrap();
        assert_eq!((clip.width, clip.height), (1080, 1920));
        assert!((clip.fps - 30.0).abs() < 0.01, "fps {}", clip.fps);
        assert_seconds(clip.duration, scene.duration, 0.1, "clip");
    }
    assert!(dir.join("coded/style.js").is_file());

    // The Final Video is the clips under Captions and the voices.
    let video = production.final_video.expect("a Final Video");
    let probe = compositor.probe(&video).await.unwrap();
    assert_eq!((probe.width, probe.height), (1080, 1920));
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    assert!(probe.has_audio);
    assert_seconds(probe.duration, Duration::from_secs(15), 1.5, "Final Video");
    for at in [1.0, 5.0, 9.0] {
        let captions = caption_pixels(&video, at);
        assert!(captions > 50, "a Caption is shown at {at}s ({captions} px)");
    }

    // Nothing is paid for.
    let entries = studio.production_spending(id).await.unwrap();
    assert!(
        entries.iter().all(|entry| entry.charge.cost == Cost::ZERO),
        "{entries:?}"
    );
    assert_eq!(production.spent, Cost::ZERO);

    // Working Files, Scene files included, go on the usual schedule.
    harness.clock.advance(time::Duration::days(15));
    assert_eq!(
        studio.delete_expired_working_files().await.unwrap(),
        vec![id]
    );
    let kept = files_below(&production_dir(harness.assets.path(), id));
    assert!(
        kept.iter().all(|file| !file.starts_with("coded/")),
        "the Scene files are deleted: {kept:?}"
    );
    assert!(kept.contains(&"final.mp4".to_owned()), "{kept:?}");
}

#[tokio::test]
async fn a_real_coded_production_calls_no_image_or_video_model() {
    // Every image and video call of these providers fails, so the
    // Production only reaches a Final Video if it makes none.
    let harness = studio_with(Providers {
        images: Arc::new(Unavailable),
        video: Arc::new(Unavailable),
        ..Providers::stand_ins()
    })
    .await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let mut start = dry_run(niche);
    start.dry_run = false;

    let id = studio.start_production(start).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(production.final_video.is_some());
    let entries = studio.production_spending(id).await.unwrap();
    assert!(
        entries.iter().all(|entry| !matches!(
            entry.charge.capability,
            Capability::Image | Capability::Video
        )),
        "{entries:?}"
    );
    assert!(
        entries
            .iter()
            .filter(|entry| matches!(entry.charge.step.as_str(), "visuals" | "render"))
            .all(|entry| entry.charge.cost == Cost::ZERO),
        "Visuals and Render cost nothing: {entries:?}"
    );
}

#[tokio::test]
async fn switching_a_niche_to_coded_does_not_change_a_running_production() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio.start_production(dry_run(niche)).await.unwrap();
    common::work_to_storyboard_gate(studio, id).await;
    set_source(studio, niche, VisualSource::Coded).await;
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let storyboard = studio.storyboard(id).await.unwrap().expect("a Storyboard");
    assert!(
        storyboard
            .scenes
            .iter()
            .all(|scene| scene.still.is_some() && scene.brief.is_none()),
        "it kept its stills: {:?}",
        storyboard.scenes
    );
    let files = files_below(&production_dir(harness.assets.path(), id));
    assert!(
        files.iter().all(|file| !file.starts_with("coded/")),
        "no Coded Scene was made: {files:?}"
    );
}

#[tokio::test]
async fn switching_a_niche_back_to_generated_does_not_change_a_running_coded_production() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;

    let id = studio.start_production(dry_run(niche)).await.unwrap();
    common::work_to_storyboard_gate(studio, id).await;
    set_source(studio, niche, VisualSource::Generated).await;

    let storyboard = studio.storyboard(id).await.unwrap().expect("a Storyboard");
    assert!(storyboard.at_gate);
    assert!(
        storyboard
            .scenes
            .iter()
            .all(|scene| scene.brief.is_some() && scene.still.is_none()),
        "{:?}",
        storyboard.scenes
    );
    assert!(!storyboard.motion_clips_available);
}

#[tokio::test]
async fn a_coded_niche_needs_no_image_model_and_ignores_its_video_model() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let coded = NicheStyle {
        visual_source: VisualSource::Coded,
        image_model: String::new(),
        video_model: Some("not-a-model".into()),
        ..NicheStyle::default()
    };

    studio
        .edit_niche_style(niche, coded.clone())
        .await
        .expect("a coded Niche saves without an image model");
    let saved = studio.niche(niche).await.unwrap().expect("exists").style;
    assert_eq!(saved.visual_source, VisualSource::Coded);
    assert_eq!(saved.coded_look, coded_look::presets()[0].look);

    let generated = NicheStyle {
        visual_source: VisualSource::Generated,
        ..coded
    };
    match studio.edit_niche_style(niche, generated).await {
        Err(SaveNicheStyleError::Invalid(problems)) => {
            assert!(problems.contains(&NicheStyleProblem::UnknownImageModel));
            assert!(problems.contains(&NicheStyleProblem::UnknownVideoModel));
        }
        other => panic!("a generated Niche still needs its models: {other:?}"),
    }
}

#[tokio::test]
async fn a_coded_look_is_stored_with_the_niche_and_refused_when_a_colour_is_bad() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let mut look: CodedLook = coded_look::presets()[1].look.clone();

    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                coded_look: look.clone(),
                ..NicheStyle::default()
            },
        )
        .await
        .expect("saved");
    let saved = studio.niche(niche).await.unwrap().expect("exists").style;
    assert_eq!(saved.coded_look, look);

    look.palette.primary = "<script>".into();
    match studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                coded_look: look,
                ..NicheStyle::default()
            },
        )
        .await
    {
        Err(SaveNicheStyleError::Invalid(problems)) => {
            assert!(
                problems
                    .iter()
                    .any(|problem| matches!(problem, NicheStyleProblem::CodedLook(_))),
                "{problems:?}"
            );
        }
        other => panic!("a bad colour is refused: {other:?}"),
    }
}

#[tokio::test]
async fn the_migration_gives_productions_made_before_it_a_render_step() {
    let (_db, pool) = TestDb::migrated_before("coded scenes").await;
    let studio = Studio::new(pool.clone());
    let niche = short_niche(&studio).await;
    // Rows as the earlier pipeline stored them: no `render` step.
    let steps = [
        "idea",
        "story",
        "recording",
        "voices",
        "storyboard",
        "visuals",
        "music",
        "assembly",
        "publish_kit",
    ];
    let past_visuals = common::insert_old_production(&pool, niche, &steps, true).await;
    let at_visuals = common::insert_old_production(&pool, niche, &steps, true).await;
    sqlx::query(
        "UPDATE production_steps SET state = 'done', finished_at = now() \
         WHERE production_id = $1 AND step IN ('idea', 'story', 'recording', 'voices', \
         'storyboard', 'visuals')",
    )
    .bind(past_visuals)
    .execute(&pool)
    .await
    .unwrap();

    db::migrate(&pool).await.unwrap();

    let state = |id: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT state FROM production_steps WHERE production_id = $1 AND step = 'render'",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(state(past_visuals).await, "done");
    assert_eq!(state(at_visuals).await, "pending");
    // Both were made with generated visuals, and the Niche stays generated.
    let sources: Vec<String> = sqlx::query_scalar("SELECT visual_source FROM productions")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(sources, ["generated", "generated"]);
    let niche = studio.niche(niche).await.unwrap().expect("exists");
    assert_eq!(niche.style.visual_source, VisualSource::Generated);
}
