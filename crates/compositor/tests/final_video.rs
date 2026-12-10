//! The Compositor's public interface: a Timeline goes in, a Final Video
//! file comes out, and its properties are read back with `ffmpeg` and
//! `ffprobe` (US 71, 78, 80, 81).
//!
//! Frames are kept small here so renders stay quick; the Seam 1 tests in
//! `studio` cover full 1080p Final Videos.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use compositor::{
    CaptionLine, CaptionStyle, CaptionWord, Captions, Compositor, Ducking, Motion, PlacedAudio,
    SceneVisual, Timeline, Visual,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("compositor-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `ffmpeg` with `args` and returns its stdout and stderr.
fn ffmpeg(args: &[&str]) -> (Vec<u8>, String) {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-y"])
        .args(args)
        .output()
        .expect("ffmpeg runs");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "ffmpeg {args:?} failed: {stderr}");
    (output.stdout, stderr)
}

fn path(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

/// A still with plenty of detail, so any camera motion changes the frame.
fn detailed_still(dir: &TempDir) -> PathBuf {
    let still = dir.join("still.png");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=480x480:d=1",
        "-frames:v",
        "1",
        path(&still),
    ]);
    still
}

/// A plain black still.
fn black_still(dir: &TempDir) -> PathBuf {
    let still = dir.join("black.png");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=320x320:d=1",
        "-frames:v",
        "1",
        path(&still),
    ]);
    still
}

/// A sine tone of `frequency` Hz lasting `seconds`.
fn tone(dir: &TempDir, name: &str, frequency: u32, seconds: f64) -> PathBuf {
    let file = dir.join(name);
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &format!("sine=f={frequency}:d={seconds}"),
        path(&file),
    ]);
    file
}

/// The frame shown at `at`, as `width` × `height` RGB pixels.
fn frame(video: &Path, at: f64, width: u32, height: u32) -> Vec<u8> {
    let (pixels, _) = ffmpeg(&[
        "-ss",
        &format!("{at:.3}"),
        "-i",
        path(video),
        "-frames:v",
        "1",
        "-vf",
        &format!("scale={width}:{height}"),
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ]);
    assert_eq!(pixels.len(), (width * height * 3) as usize);
    pixels
}

/// Mean absolute difference between two frames, 0–255.
fn difference(a: &[u8], b: &[u8]) -> f64 {
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    total as f64 / a.len() as f64
}

/// Pixels that are near white.
fn white_pixels(rgb: &[u8]) -> usize {
    rgb.chunks(3)
        .filter(|p| p.iter().all(|channel| *channel > 200))
        .count()
}

/// Pixels in the Karaoke accent red (strong red, little green or blue).
fn red_pixels(rgb: &[u8]) -> usize {
    rgb.chunks(3)
        .filter(|p| p[0] > 180 && p[1] < 110 && p[2] < 110)
        .count()
}

/// The mean level in dB of the `frequency` Hz band of `file`'s audio
/// between `from` and `from + 1 s`.
fn band_level(file: &Path, from: f64, frequency: u32) -> f64 {
    let (_, stderr) = ffmpeg(&[
        "-ss",
        &format!("{from:.3}"),
        "-t",
        "1",
        "-i",
        path(file),
        "-af",
        &format!("bandpass=f={frequency}:width_type=q:w=8,volumedetect"),
        "-f",
        "null",
        "-",
    ]);
    stderr
        .lines()
        .find_map(|line| line.split("mean_volume:").nth(1))
        .and_then(|value| value.trim().trim_end_matches("dB").trim().parse().ok())
        .expect("volumedetect reports a mean volume")
}

fn still_scene(image: &Path, motion: Motion, seconds: f64) -> SceneVisual {
    SceneVisual {
        visual: Visual::AnimatedStill {
            image: image.to_owned(),
            motion,
        },
        duration: Duration::from_secs_f64(seconds),
    }
}

fn timeline(width: u32, height: u32, scenes: Vec<SceneVisual>) -> Timeline {
    Timeline {
        width,
        height,
        fps: 30,
        scenes,
        voices: Vec::new(),
        music: None,
        ducking: Ducking::default(),
        sound_effects: Vec::new(),
        captions: None,
    }
}

fn word(text: &str, start: f64, end: f64) -> CaptionWord {
    CaptionWord {
        text: text.into(),
        start: Duration::from_secs_f64(start),
        end: Duration::from_secs_f64(end),
    }
}

#[tokio::test]
async fn every_animated_still_moves_for_its_whole_scene() {
    let dir = TempDir::new();
    let still = detailed_still(&dir);
    let seconds = 1.5;
    let scenes = Motion::ALL
        .into_iter()
        .map(|motion| still_scene(&still, motion, seconds))
        .collect();
    let output = dir.join("motion.mp4");

    let compositor = Compositor::default();
    compositor
        .render(&timeline(320, 568, scenes), &output)
        .await
        .expect("renders");

    let probe = compositor.probe(&output).await.unwrap();
    assert_eq!((probe.width, probe.height), (320, 568));
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    let total = seconds * Motion::ALL.len() as f64;
    assert!(
        (probe.duration.as_secs_f64() - total).abs() < 0.1,
        "duration {:?}",
        probe.duration
    );
    for (index, motion) in Motion::ALL.into_iter().enumerate() {
        let start = index as f64 * seconds;
        let first = frame(&output, start + 0.05, 64, 112);
        let last = frame(&output, start + seconds - 0.1, 64, 112);
        let moved = difference(&first, &last);
        assert!(moved > 2.0, "{motion:?} barely moves ({moved:.2})");
    }
}

#[tokio::test]
async fn a_final_video_is_1080p30_in_either_format() {
    let dir = TempDir::new();
    let still = detailed_still(&dir);
    let compositor = Compositor::default();
    for (width, height) in [(1080, 1920), (1920, 1080)] {
        let output = dir.join(&format!("{width}x{height}.mp4"));
        let scenes = vec![
            still_scene(&still, Motion::Parallax, 0.6),
            still_scene(&still, Motion::ZoomIn, 0.6),
        ];
        compositor
            .render(&timeline(width, height, scenes), &output)
            .await
            .expect("renders");
        let probe = compositor.probe(&output).await.unwrap();
        assert_eq!((probe.width, probe.height), (width, height));
        assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
        assert!(probe.has_audio);
    }
}

#[tokio::test]
async fn background_music_is_ducked_whenever_a_line_is_spoken() {
    let dir = TempDir::new();
    let still = black_still(&dir);
    let music = tone(&dir, "music.wav", 220, 2.5);
    let voice = tone(&dir, "voice.wav", 1000, 2.0);
    let output = dir.join("ducked.mp4");
    let mut timeline = timeline(160, 284, vec![still_scene(&still, Motion::ZoomIn, 6.0)]);
    timeline.voices = vec![PlacedAudio {
        path: voice,
        start: Duration::from_secs(2),
    }];
    timeline.music = Some(music);

    Compositor::default()
        .render(&timeline, &output)
        .await
        .expect("renders");

    let before = band_level(&output, 0.5, 220);
    let during = band_level(&output, 2.5, 220);
    let after = band_level(&output, 4.6, 220);
    assert!(
        before - during >= 8.0,
        "music is not lowered under the Line: {before:.1} dB before, {during:.1} dB during"
    );
    assert!(
        after - during >= 8.0,
        "music does not come back after the Line: {during:.1} dB during, {after:.1} dB after"
    );
    assert!(before > -60.0, "music is audible ({before:.1} dB)");
}

#[tokio::test]
async fn background_music_sits_at_the_chosen_ducking_level_under_a_line() {
    let dir = TempDir::new();
    let still = black_still(&dir);
    let music = tone(&dir, "music.wav", 220, 2.5);
    // Far from the music's pitch, so none of the voice is measured as music.
    let voice = tone(&dir, "voice.wav", 4000, 2.0);
    for decibels in [6, 24] {
        let output = dir.join(&format!("ducked-{decibels}.mp4"));
        let mut timeline = timeline(160, 284, vec![still_scene(&still, Motion::ZoomIn, 5.0)]);
        timeline.voices = vec![PlacedAudio {
            path: voice.clone(),
            start: Duration::from_secs(2),
        }];
        timeline.music = Some(music.clone());
        timeline.ducking = Ducking::decibels_down(decibels);

        Compositor::default()
            .render(&timeline, &output)
            .await
            .expect("renders");

        let before = band_level(&output, 0.5, 220);
        let during = band_level(&output, 2.6, 220);
        let lowered = before - during;
        assert!(
            (lowered - f64::from(decibels)).abs() <= 2.5,
            "music is {lowered:.1} dB lower under the Line, not {decibels} dB"
        );
    }
}

#[tokio::test]
async fn a_sound_effect_plays_at_its_moment_without_ducking_the_music() {
    let dir = TempDir::new();
    let still = black_still(&dir);
    let music = tone(&dir, "music.wav", 220, 2.5);
    let effect = tone(&dir, "effect.wav", 3000, 1.0);
    let output = dir.join("effect.mp4");
    let mut timeline = timeline(160, 284, vec![still_scene(&still, Motion::ZoomIn, 5.0)]);
    timeline.music = Some(music);
    timeline.sound_effects = vec![PlacedAudio {
        path: effect,
        start: Duration::from_secs(2),
    }];

    Compositor::default()
        .render(&timeline, &output)
        .await
        .expect("renders");

    let effect_before = band_level(&output, 0.5, 3000);
    let effect_at = band_level(&output, 2.0, 3000);
    assert!(
        effect_at - effect_before >= 20.0,
        "the Sound Effect is not heard at its moment: {effect_before:.1} dB before, \
         {effect_at:.1} dB at 2 s"
    );
    let music_before = band_level(&output, 0.5, 220);
    let music_at = band_level(&output, 2.0, 220);
    assert!(
        (music_before - music_at).abs() <= 2.0,
        "the music is ducked under a Sound Effect: {music_before:.1} dB before, \
         {music_at:.1} dB during"
    );
}

#[tokio::test]
async fn captions_are_burned_in_word_by_word() {
    let dir = TempDir::new();
    let still = black_still(&dir);
    let compositor = Compositor::default();
    let lines = vec![CaptionLine {
        words: vec![word("malam", 1.0, 1.4), word("itu", 1.5, 1.9)],
    }];
    let (width, height) = (360, 640);

    let mut captioned = timeline(
        width,
        height,
        vec![still_scene(&still, Motion::ZoomIn, 3.0)],
    );
    captioned.captions = Some(Captions {
        style: CaptionStyle::BoldPop,
        lines: lines.clone(),
    });
    let output = dir.join("captions.mp4");
    compositor
        .render(&captioned, &output)
        .await
        .expect("renders");

    let silent = white_pixels(&frame(&output, 0.5, width, height));
    let first = white_pixels(&frame(&output, 1.2, width, height));
    let both = white_pixels(&frame(&output, 1.7, width, height));
    assert_eq!(silent, 0, "no Caption before the first word");
    assert!(first > 50, "the first word is shown ({first} px)");
    assert!(
        both > first + 20,
        "the second word joins the first ({first} px, then {both} px)"
    );

    let mut karaoke = captioned.clone();
    karaoke.captions = Some(Captions {
        style: CaptionStyle::Karaoke,
        lines,
    });
    let output = dir.join("karaoke.mp4");
    compositor.render(&karaoke, &output).await.expect("renders");
    let lit = frame(&output, 1.7, width, height);
    assert!(
        red_pixels(&lit) > 50,
        "the spoken word lights up in the accent colour"
    );
    assert!(white_pixels(&lit) > 50, "the other words stay white");

    let mut plain = captioned;
    plain.captions = None;
    let output = dir.join("plain.mp4");
    compositor.render(&plain, &output).await.expect("renders");
    assert_eq!(white_pixels(&frame(&output, 1.7, width, height)), 0);
}

/// A Motion Clip as a video model returns it: `size`, 24 fps, `seconds`
/// long, a plain `colour` picture, and a loud 1 kHz tone on its own audio
/// track.
fn clip(dir: &TempDir, name: &str, colour: &str, size: &str, seconds: f64) -> PathBuf {
    let file = dir.join(name);
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &format!("color=c={colour}:s={size}:r=24:d={seconds}"),
        "-f",
        "lavfi",
        "-i",
        &format!("sine=f=1000:d={seconds}"),
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-shortest",
        path(&file),
    ]);
    file
}

fn clip_scene(clips: Vec<PathBuf>, seconds: f64) -> SceneVisual {
    SceneVisual {
        visual: Visual::MotionClip { clips },
        duration: Duration::from_secs_f64(seconds),
    }
}

/// The mean colour of an RGB frame.
fn mean_colour(rgb: &[u8]) -> [f64; 3] {
    let pixels = (rgb.len() / 3) as f64;
    let mut sum = [0.0; 3];
    for pixel in rgb.chunks(3) {
        for (channel, value) in pixel.iter().enumerate() {
            sum[channel] += f64::from(*value);
        }
    }
    sum.map(|total| total / pixels)
}

#[tokio::test]
async fn a_motion_clip_is_trimmed_to_its_scene_upscaled_and_its_audio_discarded() {
    let dir = TempDir::new();
    let still = black_still(&dir);
    // Low resolution, 24 fps, longer than its Scene, with a loud tone.
    let green = clip(&dir, "green.mp4", "green", "90x160", 3.0);
    let output = dir.join("clip.mp4");
    let timeline = timeline(
        360,
        640,
        vec![
            clip_scene(vec![green], 1.5),
            still_scene(&still, Motion::ZoomIn, 1.0),
        ],
    );

    let compositor = Compositor::default();
    compositor
        .render(&timeline, &output)
        .await
        .expect("renders");

    let probe = compositor.probe(&output).await.unwrap();
    assert_eq!(
        (probe.width, probe.height),
        (360, 640),
        "upscaled to the frame"
    );
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    assert!(
        (probe.duration.as_secs_f64() - 2.5).abs() < 0.1,
        "the clip is trimmed to its 1.5 s Scene: {:?}",
        probe.duration
    );
    let [_, g, _] = mean_colour(&frame(&output, 0.7, 36, 64));
    assert!(g > 80.0, "the clip plays in its Scene (green {g:.0})");
    let [_, g, _] = mean_colour(&frame(&output, 2.0, 36, 64));
    assert!(
        g < 30.0,
        "the next Scene follows after 1.5 s (green {g:.0})"
    );
    assert!(probe.has_audio);
    let level = band_level(&output, 0.2, 1000);
    assert!(
        level < -60.0,
        "the clip's own audio is heard ({level:.1} dB)"
    );
}

#[tokio::test]
async fn a_scene_longer_than_one_clip_plays_its_clips_back_to_back() {
    let dir = TempDir::new();
    let red = clip(&dir, "red.mp4", "red", "160x284", 1.0);
    let blue = clip(&dir, "blue.mp4", "blue", "160x284", 1.0);
    let output = dir.join("split.mp4");
    // Two 1 s clips for a 2.5 s Scene: the last frame holds to the end.
    let timeline = timeline(160, 284, vec![clip_scene(vec![red, blue], 2.5)]);

    let compositor = Compositor::default();
    compositor
        .render(&timeline, &output)
        .await
        .expect("renders");

    let probe = compositor.probe(&output).await.unwrap();
    assert!(
        (probe.duration.as_secs_f64() - 2.5).abs() < 0.1,
        "duration {:?}",
        probe.duration
    );
    let [r, _, b] = mean_colour(&frame(&output, 0.5, 32, 56));
    assert!(r > 150.0 && b < 60.0, "first clip first ({r:.0}, {b:.0})");
    let [r, _, b] = mean_colour(&frame(&output, 1.5, 32, 56));
    assert!(b > 150.0 && r < 60.0, "then the second ({r:.0}, {b:.0})");
    let [r, _, b] = mean_colour(&frame(&output, 2.3, 32, 56));
    assert!(
        b > 150.0 && r < 60.0,
        "its last frame holds ({r:.0}, {b:.0})"
    );
}

#[tokio::test]
async fn the_last_frame_of_a_clip_can_start_the_next() {
    let dir = TempDir::new();
    let red = clip(&dir, "red.mp4", "red", "160x284", 0.5);
    let blue = clip(&dir, "blue.mp4", "blue", "160x284", 0.5);
    let both = dir.join("both.mp4");
    Compositor::default()
        .render(
            &timeline(160, 284, vec![clip_scene(vec![red, blue], 1.0)]),
            &both,
        )
        .await
        .expect("renders");
    let last = dir.join("last.png");

    Compositor::default()
        .last_frame(&both, &last)
        .await
        .expect("extracts");

    let (pixels, _) = ffmpeg(&[
        "-i",
        path(&last),
        "-vf",
        "scale=16:28",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ]);
    let [r, _, b] = mean_colour(&pixels);
    assert!(
        b > 150.0 && r < 60.0,
        "the last frame is blue ({r:.0}, {b:.0})"
    );
}

#[tokio::test]
async fn a_browser_recording_without_a_stated_duration_is_timed_by_decoding_it() {
    let dir = TempDir::new();
    // Streamed WebM, as a browser's MediaRecorder writes it: the container
    // never says how long it is.
    let (webm, _) = ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=f=440:d=2.5",
        "-c:a",
        "libopus",
        "-f",
        "webm",
        "pipe:1",
    ]);
    let take = dir.join("take.webm");
    std::fs::write(&take, webm).unwrap();

    let duration = Compositor::default().duration(&take).await.unwrap();

    assert!(
        duration.abs_diff(Duration::from_millis(2_500)) < Duration::from_millis(60),
        "{duration:?}"
    );
}

/// A Coded Scene clip as the renderer writes it: H.264, 30 fps, a plain
/// `colour` picture, and no audio track at all.
fn coded_clip(dir: &TempDir, name: &str, colour: &str, size: &str, seconds: f64) -> PathBuf {
    let file = dir.join(name);
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &format!("color=c={colour}:s={size}:r=30:d={seconds}"),
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-an",
        path(&file),
    ]);
    file
}

#[tokio::test]
async fn coded_scene_clips_play_under_captions_and_join_with_hard_cuts() {
    let dir = TempDir::new();
    let green = coded_clip(&dir, "scene-1.mp4", "green", "360x640", 1.0);
    let blue = coded_clip(&dir, "scene-2.mp4", "blue", "360x640", 1.0);
    let voice = tone(&dir, "voice.wav", 1000, 0.8);
    let (width, height) = (360, 640);

    // A Coded Scene is a clip of exactly its Scene's length: no trimming,
    // no holding, and nothing between the two Scenes.
    let mut coded = timeline(
        width,
        height,
        vec![clip_scene(vec![green], 1.0), clip_scene(vec![blue], 1.0)],
    );
    coded.voices = vec![PlacedAudio {
        path: voice,
        start: Duration::from_millis(100),
    }];
    coded.captions = Some(Captions {
        style: CaptionStyle::BoldPop,
        lines: vec![CaptionLine {
            words: vec![word("malam", 0.3, 0.7)],
        }],
    });
    let output = dir.join("coded.mp4");
    let compositor = Compositor::default();
    compositor.render(&coded, &output).await.expect("renders");

    let probe = compositor.probe(&output).await.unwrap();
    assert_eq!((probe.width, probe.height), (width, height));
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    assert!(
        (probe.duration.as_secs_f64() - 2.0).abs() < 0.1,
        "duration {:?}",
        probe.duration
    );
    assert!(
        probe.has_audio,
        "the voice plays although the clips are silent"
    );

    let with_caption = frame(&output, 0.5, width, height);
    assert!(
        white_pixels(&with_caption) > 50,
        "the Caption is burned in over the clip"
    );
    assert_eq!(white_pixels(&frame(&output, 0.1, width, height)), 0);
    assert!(
        mean_colour(&with_caption)[1] > 80.0,
        "the first Scene's clip plays under it"
    );

    // Hard cut: the last frame of one Scene and the first of the next are
    // each a clean picture, never a blend.
    let [r, g, b] = mean_colour(&frame(&output, 0.96, 36, 64));
    assert!(g > 80.0 && r < 30.0 && b < 30.0, "green before the cut");
    let [r, g, b] = mean_colour(&frame(&output, 1.04, 36, 64));
    assert!(b > 150.0 && r < 30.0 && g < 30.0, "blue right after it");
}
