//! Seam 1: the Final Video is really assembled (US 71, 77, 78, 80, 81):
//! Animated Stills, Captions as the Niche sets them, Background Music
//! from the local library by the Story's mood, 1080p30 in either Format.

mod common;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use common::{TempDir, short_niche, studio, studio_with};
use compositor::Compositor;
use providers::Providers;
use providers::stand_in::Unavailable;
use studio::{AspectRatio, Format, NicheStyle, ProductionStatus, StartProduction, Step, StepState};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn manual(niche: studio::NicheId, dry_run: bool) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run,
        narrator_voice: None,
    }
}

fn ffmpeg(args: &[&str]) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-loglevel", "error", "-y"])
        .args(args)
        .output()
        .expect("ffmpeg runs");
    assert!(
        output.status.success(),
        "ffmpeg {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// A music track: a sine tone at `frequency` Hz.
fn track(path: &Path, frequency: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &format!("sine=f={frequency}:d=4"),
        path.to_str().unwrap(),
    ]);
}

/// Near-white pixels in the frame shown at `at` seconds. The stand-in
/// stills are dark red, so only Captions are white.
fn white_pixels(video: &Path, at: f64) -> usize {
    let rgb = ffmpeg(&[
        "-ss",
        &format!("{at:.3}"),
        "-i",
        video.to_str().unwrap(),
        "-frames:v",
        "1",
        "-vf",
        "scale=270:-2",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ]);
    rgb.chunks(3)
        .filter(|p| p.iter().all(|channel| *channel > 200))
        .count()
}

fn assert_near(actual: Duration, target: Duration) {
    let (actual, target) = (actual.as_secs_f64(), target.as_secs_f64());
    assert!(
        (actual - target).abs() <= target * 0.1,
        "duration {actual:.2}s is not within ±10% of {target:.2}s"
    );
}

#[tokio::test]
async fn library_music_is_picked_by_mood_and_captions_are_burned_in() {
    // Generated music is unavailable, so the Niche's library is used.
    let harness = studio_with(Providers {
        music: Arc::new(Unavailable),
        ..Providers::stand_ins()
    })
    .await;
    let studio = &harness.studio;
    let library = TempDir::new();
    track(&library.path().join("ceria/riang.wav"), 880);
    track(&library.path().join("misterius/hening.wav"), 220);
    track(&library.path().join("misterius/.cache.wav"), 440);
    track(&library.path().join("lepas.wav"), 660);
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                music_folder: Some(library.path().to_owned()),
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");

    let id = studio.start_production(manual(niche, false)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let music = production
        .steps
        .iter()
        .find(|step| step.step == Step::Music)
        .expect("a Music step");
    assert_eq!(music.state, StepState::Done);
    let detail = music.detail.clone().unwrap_or_default();
    assert!(
        detail.contains("misterius") && detail.contains("hening.wav"),
        "the Story's mood picks the track: {detail:?}"
    );

    let video = production.final_video.expect("a Final Video");
    let probe = Compositor::default().probe(&video).await.unwrap();
    assert_eq!((probe.width, probe.height), (1080, 1920));
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    assert!(probe.has_audio);
    assert_near(probe.duration, Duration::from_secs(15));
    for at in [1.0, 5.0, 9.0] {
        let captions = white_pixels(&video, at);
        assert!(captions > 50, "a Caption is shown at {at}s ({captions} px)");
    }
}

#[tokio::test]
async fn captions_are_left_out_when_the_niche_turns_them_off() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                captions: false,
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");

    let mut start = manual(niche, true);
    start.format = Some(Format {
        aspect_ratio: AspectRatio::Horizontal,
        duration_seconds: 15,
    });
    let id = studio.start_production(start).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let video = production.final_video.expect("a Final Video");
    let probe = Compositor::default().probe(&video).await.unwrap();
    assert_eq!((probe.width, probe.height), (1920, 1080));
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    assert!(probe.has_audio);
    assert_near(probe.duration, Duration::from_secs(15));
    for at in [1.0, 5.0, 9.0] {
        assert_eq!(white_pixels(&video, at), 0, "no Caption at {at}s");
    }
}

#[tokio::test]
async fn without_generated_music_or_a_library_the_production_fails_at_music() {
    let harness = studio_with(Providers {
        music: Arc::new(Unavailable),
        ..Providers::stand_ins()
    })
    .await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio.start_production(manual(niche, false)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Failed);
    assert_eq!(production.step, Step::Music);
    assert!(production.final_video.is_none());
}
