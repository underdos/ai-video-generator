//! Seam 2: cleaning up a Recorded Line's take with `ffmpeg` (spec #41,
//! US 22): leading and trailing silence trimmed, loudness normalised to
//! the TTS Lines' level, and converted to the Working File format. The
//! fixture takes are made with `ffmpeg` and measured with its `ebur128`
//! filter, independently of the cleanup.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use compositor::{Compositor, CompositorError, TAKE_EXTENSION, TAKE_LOUDNESS_LUFS};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("take-test-{}", uuid::Uuid::new_v4()));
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

fn path(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

/// Runs `ffmpeg` with `args` and returns its stderr.
fn ffmpeg(args: &[&str]) -> String {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-y"])
        .args(args)
        .output()
        .expect("ffmpeg runs");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "ffmpeg {args:?} failed: {stderr}");
    stderr
}

/// A take: `before` seconds of silence, `speech` seconds of a
/// speech-like tone (300 Hz, its level swinging 3 times a second) at
/// `amplitude` (of full scale), then `after` seconds of silence, with
/// `channels` channels, encoded by `codec` into `name`.
#[allow(clippy::too_many_arguments)]
fn fixture(
    dir: &TempDir,
    name: &str,
    before: f64,
    speech: f64,
    after: f64,
    amplitude: f64,
    channels: u32,
    codec: &[&str],
) -> PathBuf {
    let file = dir.join(name);
    let silence = |seconds: f64| format!("aevalsrc=0|0:s=48000:d={seconds}");
    let tone = format!(
        "aevalsrc={amplitude}*sin(2*PI*300*t)*(0.6+0.4*sin(2*PI*3*t))|\
         {amplitude}*sin(2*PI*300*t)*(0.6+0.4*sin(2*PI*3*t)):s=48000:d={speech}"
    );
    let layout = if channels == 1 { "mono" } else { "stereo" };
    let graph = format!("[0][1][2]concat=n=3:v=0:a=1,aformat=channel_layouts={layout}");
    let mut args = vec![
        "-f".to_owned(),
        "lavfi".to_owned(),
        "-i".to_owned(),
        silence(before),
        "-f".to_owned(),
        "lavfi".to_owned(),
        "-i".to_owned(),
        tone,
        "-f".to_owned(),
        "lavfi".to_owned(),
        "-i".to_owned(),
        silence(after),
        "-filter_complex".to_owned(),
        graph,
    ];
    args.extend(codec.iter().map(|arg| (*arg).to_owned()));
    args.push(path(&file).to_owned());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    ffmpeg(&args);
    file
}

/// Integrated loudness of `file` in LUFS, as `ebur128` measures it.
fn loudness(file: &Path) -> f64 {
    let stderr = ffmpeg(&["-i", path(file), "-af", "ebur128", "-f", "null", "-"]);
    let summary = stderr.rsplit("Summary:").next().expect("a summary");
    summary
        .lines()
        .find_map(|line| line.trim().strip_prefix("I:"))
        .and_then(|value| value.trim().trim_end_matches("LUFS").trim().parse().ok())
        .unwrap_or_else(|| panic!("no integrated loudness in {summary}"))
}

/// The codec and channel count of `file`'s audio.
fn audio_stream(file: &Path) -> (String, u64) {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name,channels",
            "-of",
            "json",
            path(file),
        ])
        .output()
        .expect("ffprobe runs");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    let stream = &json["streams"][0];
    (
        stream["codec_name"].as_str().unwrap_or_default().to_owned(),
        stream["channels"].as_u64().unwrap_or_default(),
    )
}

fn assert_trimmed(duration: Duration, speech: f64) {
    let seconds = duration.as_secs_f64();
    assert!(
        seconds >= speech - 0.05 && seconds <= speech + 0.4,
        "{seconds:.3}s left of {speech}s of speech"
    );
}

fn assert_normalised(file: &Path) {
    let lufs = loudness(file);
    assert!(
        (lufs - TAKE_LOUDNESS_LUFS).abs() <= 1.0,
        "{lufs} LUFS is not within ±1 LU of {TAKE_LOUDNESS_LUFS}"
    );
}

#[tokio::test]
async fn a_quiet_take_is_trimmed_and_brought_up_to_the_tts_level() {
    let dir = TempDir::new();
    let take = fixture(&dir, "quiet.wav", 1.2, 3.0, 1.5, 0.02, 1, &[]);
    assert!(loudness(&take) < TAKE_LOUDNESS_LUFS - 10.0);
    let cleaned = dir.join(&format!("voice.{TAKE_EXTENSION}"));

    let duration = Compositor::default()
        .clean_take(&take, &cleaned)
        .await
        .unwrap();

    assert_trimmed(duration, 3.0);
    let probed = Compositor::default().duration(&cleaned).await.unwrap();
    assert!(probed.abs_diff(duration) < Duration::from_millis(60));
    assert_normalised(&cleaned);
    assert_eq!(audio_stream(&cleaned), ("mp3".to_owned(), 1));
}

#[tokio::test]
async fn a_loud_stereo_browser_recording_is_trimmed_and_turned_down() {
    let dir = TempDir::new();
    let take = fixture(
        &dir,
        "browser.webm",
        0.8,
        4.0,
        0.6,
        0.9,
        2,
        &["-c:a", "libopus", "-b:a", "64k"],
    );
    assert!(loudness(&take) > TAKE_LOUDNESS_LUFS + 5.0);
    let cleaned = dir.join(&format!("voice.{TAKE_EXTENSION}"));

    let duration = Compositor::default()
        .clean_take(&take, &cleaned)
        .await
        .unwrap();

    assert_trimmed(duration, 4.0);
    assert_normalised(&cleaned);
    assert_eq!(audio_stream(&cleaned), ("mp3".to_owned(), 1));
}

#[tokio::test]
async fn uploads_in_the_common_formats_are_cleaned_alike() {
    let dir = TempDir::new();
    let formats: [(&str, &[&str]); 3] = [
        ("upload.mp3", &["-c:a", "libmp3lame", "-b:a", "128k"]),
        ("upload.m4a", &["-c:a", "aac", "-b:a", "128k"]),
        ("upload.ogg", &["-c:a", "libvorbis"]),
    ];
    for (name, codec) in formats {
        let take = fixture(&dir, name, 0.5, 2.5, 0.5, 0.1, 2, codec);
        let cleaned = dir.join(&format!("{name}.{TAKE_EXTENSION}"));

        let duration = Compositor::default()
            .clean_take(&take, &cleaned)
            .await
            .unwrap_or_else(|error| panic!("{name}: {error}"));

        assert_trimmed(duration, 2.5);
        assert_normalised(&cleaned);
    }
}

#[tokio::test]
async fn a_phone_recording_without_silence_is_kept_whole() {
    // 16 kHz mono, 3 s and more: the length that once stalled ffmpeg
    // when trimming and normalising ran in one filter graph.
    let dir = TempDir::new();
    let take = dir.join("phone.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=f=220:d=3.2:sample_rate=16000",
        path(&take),
    ]);
    let cleaned = dir.join(&format!("voice.{TAKE_EXTENSION}"));

    let duration = Compositor::default()
        .clean_take(&take, &cleaned)
        .await
        .unwrap();

    assert_trimmed(duration, 3.2);
    assert_normalised(&cleaned);
}

#[tokio::test]
async fn a_take_without_any_sound_is_refused() {
    let dir = TempDir::new();
    let take = fixture(&dir, "silent.wav", 1.0, 1.0, 1.0, 0.0, 1, &[]);
    let cleaned = dir.join(&format!("voice.{TAKE_EXTENSION}"));

    let result = Compositor::default().clean_take(&take, &cleaned).await;

    assert!(matches!(result, Err(CompositorError::Silent)), "{result:?}");
    assert!(!cleaned.exists());
}
