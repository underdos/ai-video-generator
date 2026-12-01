//! Compositor: builds and runs the `ffmpeg` invocation for a Final Video
//! (ADR-0001), and reads files back with `ffprobe`.
//!
//! The pipeline describes the video as a [`Timeline`]: one visual per Scene
//! with its audio-driven duration (ADR-0004), every voiced Line placed at
//! its start time, and the music bed. [`Compositor::render`] turns it into
//! one `ffmpeg` call that encodes H.264/AAC at the Timeline's size and frame
//! rate.
//!
//! Extension points for later work: Animated Still motion and Motion Clips
//! are variants/fields of [`Visual`]; Captions, Sound Effects, and ducking
//! are new [`Timeline`] fields handled in `filter_graph`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Runs `ffmpeg` and `ffprobe`.
#[derive(Debug, Clone)]
pub struct Compositor {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
}

impl Default for Compositor {
    /// `ffmpeg` and `ffprobe` from `PATH`.
    fn default() -> Self {
        Self::with_binaries("ffmpeg", "ffprobe")
    }
}

/// Everything in a Final Video, in time order.
#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// One visual per Scene, played back to back.
    pub scenes: Vec<SceneVisual>,
    /// Voiced Lines, each starting at its place on the timeline.
    pub voices: Vec<PlacedAudio>,
    /// Background Music, looped to the video's length and kept under the voices.
    pub music: Option<PathBuf>,
}

impl Timeline {
    /// The Final Video's length: the sum of the Scene durations.
    pub fn duration(&self) -> Duration {
        self.scenes.iter().map(|scene| scene.duration).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneVisual {
    pub visual: Visual,
    pub duration: Duration,
}

/// What a Scene shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Visual {
    /// An Animated Still made from one image, scaled and cropped to fill
    /// the frame. (Camera motion is not applied yet.)
    AnimatedStill { image: PathBuf },
}

/// An audio file starting `start` after the beginning of the video.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedAudio {
    pub path: PathBuf,
    pub start: Duration,
}

/// What `ffprobe` says about a video file.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub width: u32,
    pub height: u32,
    /// Frames per second of the video stream.
    pub fps: f64,
    pub duration: Duration,
    pub has_audio: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CompositorError {
    #[error("the timeline has no Scenes")]
    EmptyTimeline,
    #[error("could not run {program}: {source}")]
    Spawn {
        program: String,
        source: std::io::Error,
    },
    #[error("{program} failed ({status}): {stderr}")]
    Failed {
        program: String,
        status: std::process::ExitStatus,
        stderr: String,
    },
    #[error("unexpected ffprobe output: {0}")]
    Probe(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

/// Music level under the voices (linear gain).
const MUSIC_VOLUME: f32 = 0.2;
const AUDIO_RATE: u32 = 48_000;

impl Compositor {
    pub fn with_binaries(ffmpeg: impl Into<PathBuf>, ffprobe: impl Into<PathBuf>) -> Self {
        Self {
            ffmpeg: ffmpeg.into(),
            ffprobe: ffprobe.into(),
        }
    }

    /// Encodes `timeline` into the MP4 file `output`. The file appears only
    /// once it is complete.
    pub async fn render(&self, timeline: &Timeline, output: &Path) -> Result<(), CompositorError> {
        if timeline.scenes.is_empty() {
            return Err(CompositorError::EmptyTimeline);
        }
        let partial = output.with_extension("partial.mp4");
        let result = run(&self.ffmpeg, arguments(timeline, &partial)).await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&partial).await;
        }
        result?;
        tokio::fs::rename(&partial, output).await?;
        Ok(())
    }

    /// Mixes `voices`, each at its start, into one AAC audio file `length`
    /// long (an `.m4a` at `output`), e.g. a Scene's voiced Lines for
    /// playback at the Storyboard Gate. The file appears only once complete.
    pub async fn mix_audio(
        &self,
        voices: &[PlacedAudio],
        length: Duration,
        output: &Path,
    ) -> Result<(), CompositorError> {
        let partial = output.with_extension("partial.m4a");
        let result = run(&self.ffmpeg, audio_arguments(voices, length, &partial)).await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&partial).await;
        }
        result?;
        tokio::fs::rename(&partial, output).await?;
        Ok(())
    }

    /// The playing time of an audio or video file.
    pub async fn duration(&self, file: &Path) -> Result<Duration, CompositorError> {
        let output = run(
            &self.ffprobe,
            [
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "json",
            ]
            .into_iter()
            .map(OsString::from)
            .chain([file.as_os_str().to_owned()])
            .collect(),
        )
        .await?;
        let json: serde_json::Value = serde_json::from_slice(&output)
            .map_err(|error| CompositorError::Probe(error.to_string()))?;
        json["format"]["duration"]
            .as_str()
            .and_then(|seconds| seconds.parse::<f64>().ok())
            .map(Duration::from_secs_f64)
            .ok_or_else(|| CompositorError::Probe("duration".into()))
    }

    /// Reads the size, frame rate, duration, and audio presence of `video`.
    pub async fn probe(&self, video: &Path) -> Result<Probe, CompositorError> {
        let output = run(
            &self.ffprobe,
            [
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,width,height,r_frame_rate:format=duration",
                "-of",
                "json",
            ]
            .into_iter()
            .map(OsString::from)
            .chain([video.as_os_str().to_owned()])
            .collect(),
        )
        .await?;
        parse_probe(&output)
    }
}

async fn run(program: &Path, args: Vec<OsString>) -> Result<Vec<u8>, CompositorError> {
    let name = program.display().to_string();
    let output = tokio::process::Command::new(program)
        .args(&args)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|source| CompositorError::Spawn {
            program: name.clone(),
            source,
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(5).collect();
        return Err(CompositorError::Failed {
            program: name,
            status: output.status,
            stderr: tail.into_iter().rev().collect::<Vec<_>>().join("\n"),
        });
    }
    Ok(output.stdout)
}

fn seconds(duration: Duration) -> String {
    format!("{:.3}", duration.as_secs_f64())
}

/// The `ffmpeg` arguments that render `timeline` to `output`.
fn arguments(timeline: &Timeline, output: &Path) -> Vec<OsString> {
    let fps = timeline.fps.to_string();
    let total = seconds(timeline.duration());
    let mut args = Args::default();
    args.push(["-y", "-hide_banner", "-loglevel", "error"]);

    // Inputs, in the order `filter_graph` numbers them: Scene visuals, the
    // silent base track, voices, music.
    for scene in &timeline.scenes {
        match &scene.visual {
            Visual::AnimatedStill { image } => {
                args.push(["-loop", "1", "-framerate", &fps]);
                args.push(["-t", &seconds(scene.duration), "-i"]);
                args.path(image);
            }
        }
    }
    let silence = format!("anullsrc=r={AUDIO_RATE}:cl=stereo");
    args.push(["-f", "lavfi", "-t", &total, "-i", &silence]);
    for voice in &timeline.voices {
        args.push(["-i"]);
        args.path(&voice.path);
    }
    if let Some(music) = &timeline.music {
        args.push(["-stream_loop", "-1", "-i"]);
        args.path(music);
    }

    args.push(["-filter_complex", &filter_graph(timeline)]);
    args.push(["-map", "[v]", "-map", "[a]"]);
    args.push(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23"]);
    args.push(["-pix_fmt", "yuv420p", "-r", &fps]);
    args.push(["-c:a", "aac", "-b:a", "160k", "-ar", "48000"]);
    args.push(["-movflags", "+faststart", "-t", &total]);
    args.path(output);
    args.0
}

/// The `ffmpeg` arguments that mix `voices` over `length` of silence.
fn audio_arguments(voices: &[PlacedAudio], length: Duration, output: &Path) -> Vec<OsString> {
    let total = seconds(length);
    let mut args = Args::default();
    args.push(["-y", "-hide_banner", "-loglevel", "error"]);
    let silence = format!("anullsrc=r={AUDIO_RATE}:cl=stereo");
    args.push(["-f", "lavfi", "-t", &total, "-i", &silence]);
    for voice in voices {
        args.push(["-i"]);
        args.path(&voice.path);
    }
    let mut graph = Vec::new();
    let mut mix = vec!["[0:a]".to_owned()];
    for (offset, voice) in voices.iter().enumerate() {
        let delay = voice.start.as_millis();
        graph.push(format!(
            "[{}:a]aresample={AUDIO_RATE},aformat=channel_layouts=stereo,\
             adelay=delays={delay}:all=1[a{offset}]",
            offset + 1
        ));
        mix.push(format!("[a{offset}]"));
    }
    graph.push(format!(
        "{}amix=inputs={}:duration=first:normalize=0[a]",
        mix.concat(),
        mix.len()
    ));
    args.push(["-filter_complex", &graph.join(";"), "-map", "[a]"]);
    args.push(["-c:a", "aac", "-b:a", "128k", "-ar", "48000"]);
    args.push(["-movflags", "+faststart", "-t", &total, "-f", "mp4"]);
    args.path(output);
    args.0
}

#[derive(Default)]
struct Args(Vec<OsString>);

impl Args {
    fn push<'a>(&mut self, items: impl IntoIterator<Item = &'a str>) {
        self.0.extend(items.into_iter().map(OsString::from));
    }

    fn path(&mut self, path: &Path) {
        self.0.push(path.as_os_str().to_owned());
    }
}

/// The `-filter_complex` graph: every Scene scaled to fill the frame and
/// concatenated into `[v]`; voices delayed to their start and mixed with the
/// lowered music over a silent base track into `[a]`.
fn filter_graph(timeline: &Timeline) -> String {
    let (width, height, fps) = (timeline.width, timeline.height, timeline.fps);
    let scenes = timeline.scenes.len();
    let mut graph = Vec::new();
    for index in 0..scenes {
        graph.push(format!(
            "[{index}:v]scale={width}:{height}:force_original_aspect_ratio=increase,\
             crop={width}:{height},setsar=1,fps={fps},format=yuv420p[v{index}]"
        ));
    }
    let labels: String = (0..scenes).map(|index| format!("[v{index}]")).collect();
    graph.push(format!("{labels}concat=n={scenes}:v=1:a=0[v]"));

    let base = scenes;
    let mut mix = vec![format!("[{base}:a]")];
    for (offset, voice) in timeline.voices.iter().enumerate() {
        let input = base + 1 + offset;
        let delay = voice.start.as_millis();
        graph.push(format!(
            "[{input}:a]aresample={AUDIO_RATE},aformat=channel_layouts=stereo,\
             adelay=delays={delay}:all=1[a{offset}]"
        ));
        mix.push(format!("[a{offset}]"));
    }
    if timeline.music.is_some() {
        let input = base + 1 + timeline.voices.len();
        graph.push(format!(
            "[{input}:a]aresample={AUDIO_RATE},aformat=channel_layouts=stereo,\
             volume={MUSIC_VOLUME}[music]"
        ));
        mix.push("[music]".into());
    }
    if mix.len() == 1 {
        graph.push(format!("[{base}:a]anull[a]"));
    } else {
        graph.push(format!(
            "{}amix=inputs={}:duration=first:normalize=0[a]",
            mix.concat(),
            mix.len()
        ));
    }
    graph.join(";")
}

fn parse_probe(output: &[u8]) -> Result<Probe, CompositorError> {
    let bad = |what: &str| CompositorError::Probe(what.to_owned());
    let json: serde_json::Value =
        serde_json::from_slice(output).map_err(|error| bad(&error.to_string()))?;
    let streams = json["streams"]
        .as_array()
        .ok_or_else(|| bad("no streams"))?;
    let video = streams
        .iter()
        .find(|stream| stream["codec_type"] == "video")
        .ok_or_else(|| bad("no video stream"))?;
    let has_audio = streams.iter().any(|stream| stream["codec_type"] == "audio");
    let dimension = |key: &str| {
        video[key]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| bad(key))
    };
    let fps = video["r_frame_rate"]
        .as_str()
        .and_then(|rate| {
            let (num, den) = rate.split_once('/')?;
            let (num, den): (f64, f64) = (num.parse().ok()?, den.parse().ok()?);
            (den > 0.0).then(|| num / den)
        })
        .ok_or_else(|| bad("r_frame_rate"))?;
    let duration = json["format"]["duration"]
        .as_str()
        .and_then(|seconds| seconds.parse::<f64>().ok())
        .ok_or_else(|| bad("duration"))?;
    Ok(Probe {
        width: dimension("width")?,
        height: dimension("height")?,
        fps,
        duration: Duration::from_secs_f64(duration),
        has_audio,
    })
}
