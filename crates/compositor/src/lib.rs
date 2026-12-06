//! Compositor: builds and runs the `ffmpeg` invocation for a Final Video
//! (ADR-0001), and reads files back with `ffprobe`.
//!
//! The pipeline describes the video as a [`Timeline`]: one visual per Scene
//! with its audio-driven duration (ADR-0004), every voiced Line placed at
//! its start time, and the music bed. [`Compositor::render`] turns it into
//! one `ffmpeg` call that encodes H.264/AAC at the Timeline's size and frame
//! rate.
//!
//! Animated Stills get camera motion ([`Motion`], in `motion`); Motion Clips
//! are played back to back, trimmed (or held on their last frame) to the
//! Scene's duration, scaled to the frame, and their own audio is never used
//! (US 70, 72, 82). Captions are burned in from the word timestamps
//! ([`Captions`], in `captions`), and the music is ducked under the voices
//! to the [`Ducking`] level with a sidechain compressor. Sound Effects are
//! placed at their moments on top of the mix; only the voices duck the
//! music.

mod captions;
mod motion;
mod take;

pub use captions::{CaptionLine, CaptionStyle, CaptionWord, Captions};
pub use motion::Motion;
pub use take::{TAKE_EXTENSION, TAKE_LOUDNESS_LUFS};

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The long side of a frame from [`Compositor::inspection_frame`], in
/// pixels.
pub const INSPECTION_SIDE: u32 = 1024;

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
    /// Background Music, looped to the video's length and lowered whenever
    /// a voice speaks.
    pub music: Option<PathBuf>,
    /// How far the music is lowered while a voice speaks.
    pub ducking: Ducking,
    /// Sound Effects, each starting at its moment on the timeline. They
    /// are heard over the voices and music but never lower the music.
    pub sound_effects: Vec<PlacedAudio>,
    /// Word-by-word Captions to burn in; `None` for none.
    pub captions: Option<Captions>,
}

impl Timeline {
    /// The Final Video's length: the sum of the Scene durations.
    pub fn duration(&self) -> Duration {
        self.scenes.iter().map(|scene| scene.duration).sum()
    }
}

/// How far below its usual level the Background Music sits while a voice
/// speaks, in whole decibels (US 78).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ducking {
    decibels: u8,
}

impl Ducking {
    /// The music 18 dB down under speech.
    pub const DEFAULT: Ducking = Ducking { decibels: 18 };

    /// The music `decibels` dB down under speech.
    pub const fn decibels_down(decibels: u8) -> Self {
        Self { decibels }
    }

    /// How many dB the music is lowered.
    pub const fn decibels(self) -> u8 {
        self.decibels
    }

    /// The share of the music still heard under speech (linear gain).
    fn remaining(self) -> f64 {
        10f64.powf(-f64::from(self.decibels) / 20.0)
    }
}

impl Default for Ducking {
    fn default() -> Self {
        Self::DEFAULT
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
    /// An Animated Still: one image, scaled and cropped to fill the frame,
    /// with `motion` spread over the Scene's duration.
    AnimatedStill { image: PathBuf, motion: Motion },
    /// A Motion Clip: video files from a video model, played back to back,
    /// then cut at the Scene's duration (or held on the last frame when
    /// they are shorter). Each is scaled and cropped to fill the frame at
    /// the Timeline's frame rate; any audio track they have is discarded.
    MotionClip { clips: Vec<PathBuf> },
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
    #[error("a Motion Clip Scene has no clips")]
    NoClips,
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
    /// A take with no sound in it.
    #[error("the take has no sound")]
    Silent,
    #[error("ffmpeg did not finish in time")]
    TimedOut,
    #[error("unexpected ffprobe output: {0}")]
    Probe(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

/// Music level while nobody speaks (linear gain).
const MUSIC_VOLUME: f32 = 0.3;
/// The sidechain compressor that silences the music while a voice speaks:
/// the voices, boosted 36 dB as the key, push it far past the threshold
/// within 10 ms of speech, and it lets the music back up over 300 ms after
/// it. Mixing the silenced music with the share of the original music that
/// the [`Ducking`] level keeps sets how far the music is lowered.
const DUCKING: &str =
    "sidechaincompress=threshold=0.01:ratio=20:attack=10:release=300:makeup=1:level_sc=64";
/// Sound Effect level (linear gain): under the voices, over the music.
const SOUND_EFFECT_VOLUME: f32 = 0.6;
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
        if timeline
            .scenes
            .iter()
            .any(|scene| matches!(&scene.visual, Visual::MotionClip { clips } if clips.is_empty()))
        {
            return Err(CompositorError::NoClips);
        }
        let partial = output.with_extension("partial.mp4");
        let captions = match &timeline.captions {
            Some(captions) => {
                let script = output.with_extension("captions.ass");
                let text = captions::script(captions, timeline.width, timeline.height);
                tokio::fs::write(&script, text).await?;
                Some(script)
            }
            None => None,
        };
        let result = run(
            &self.ffmpeg,
            arguments(timeline, captions.as_deref(), &partial),
        )
        .await;
        if let Some(script) = &captions {
            let _ = tokio::fs::remove_file(script).await;
        }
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

    /// Writes the last frame of `video` as the image `output` (PNG), e.g.
    /// to start the next clip of a long Motion Clip Scene where the last
    /// one ended. The file appears only once complete.
    pub async fn last_frame(&self, video: &Path, output: &Path) -> Result<(), CompositorError> {
        let partial = output.with_extension("partial.png");
        let mut args = Args::default();
        args.push([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-sseof",
            "-0.5",
            "-i",
        ]);
        args.path(video);
        // Every frame of the last half second goes through; `-update`
        // keeps overwriting the image, so the last one stays.
        args.push(["-an", "-update", "1", "-f", "image2", "-c:v", "png"]);
        args.path(&partial);
        let result = run(&self.ffmpeg, args.0).await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&partial).await;
        }
        result?;
        tokio::fs::rename(&partial, output).await?;
        Ok(())
    }

    /// One frame of `input` (an image, or a video at `at`) as a JPEG at
    /// most [`INSPECTION_SIDE`] pixels on its long side, for a vision
    /// model to look at.
    pub async fn inspection_frame(
        &self,
        input: &Path,
        at: Option<Duration>,
        output: &Path,
    ) -> Result<(), CompositorError> {
        let partial = output.with_extension("partial.jpg");
        let mut args = Args::default();
        args.push(["-y", "-hide_banner", "-loglevel", "error"]);
        if let Some(at) = at {
            let at = format!("{:.3}", at.as_secs_f64());
            args.push(["-ss", at.as_str()]);
        }
        args.push(["-i"]);
        args.path(input);
        let scale = format!(
            "scale={INSPECTION_SIDE}:{INSPECTION_SIDE}:force_original_aspect_ratio=decrease"
        );
        args.push(["-an", "-frames:v", "1", "-vf"]);
        args.push([scale.as_str()]);
        args.push(["-q:v", "3", "-f", "image2", "-c:v", "mjpeg"]);
        args.path(&partial);
        let result = run(&self.ffmpeg, args.0).await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&partial).await;
        }
        result?;
        tokio::fs::rename(&partial, output).await?;
        Ok(())
    }

    /// The playing time of an audio or video file. A file whose container
    /// does not say (a browser's WebM recording) is decoded to find out.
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
        let stated = json["format"]["duration"]
            .as_str()
            .and_then(|seconds| seconds.parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .map(Duration::from_secs_f64);
        match stated {
            Some(duration) => Ok(duration),
            None => self.decoded_duration(file).await,
        }
    }

    /// The playing time of `file`'s first audio stream, by decoding it.
    async fn decoded_duration(&self, file: &Path) -> Result<Duration, CompositorError> {
        let mut args = Args::default();
        args.push(["-hide_banner", "-nostats", "-v", "error", "-i"]);
        args.path(file);
        args.push(["-map", "0:a:0", "-f", "null", "-progress", "pipe:1", "-"]);
        let output = run(&self.ffmpeg, args.0).await?;
        String::from_utf8_lossy(&output)
            .lines()
            .filter_map(|line| line.strip_prefix("out_time_us="))
            .filter_map(|micros| micros.trim().parse::<u64>().ok())
            .next_back()
            .map(Duration::from_micros)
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
    Ok(run_output(program, args).await?.stdout)
}

/// Runs `program` like [`run`] and returns what it wrote to stderr, e.g.
/// a filter's measurements.
async fn run_for_stderr(program: &Path, args: Vec<OsString>) -> Result<String, CompositorError> {
    let output = run_output(program, args).await?;
    Ok(String::from_utf8_lossy(&output.stderr).into_owned())
}

async fn run_output(
    program: &Path,
    args: Vec<OsString>,
) -> Result<std::process::Output, CompositorError> {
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
    Ok(output)
}

fn seconds(duration: Duration) -> String {
    format!("{:.3}", duration.as_secs_f64())
}

/// The number of frames `duration` lasts at `fps` (at least one).
fn frames(duration: Duration, fps: u32) -> u32 {
    let frames = (duration.as_secs_f64() * f64::from(fps)).round();
    if frames >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        (frames as u32).max(1)
    }
}

/// The `ffmpeg` arguments that render `timeline` to `output`, burning in
/// the Captions script at `captions`.
fn arguments(timeline: &Timeline, captions: Option<&Path>, output: &Path) -> Vec<OsString> {
    let fps = timeline.fps.to_string();
    let total = seconds(timeline.duration());
    let mut args = Args::default();
    args.push(["-y", "-hide_banner", "-loglevel", "error"]);

    // Inputs, in the order `filter_graph` numbers them: Scene visuals, the
    // silent base track, voices, music, Sound Effects.
    for scene in &timeline.scenes {
        match &scene.visual {
            Visual::AnimatedStill { image, .. } => {
                // One frame; `zoompan` makes the Scene's frames from it.
                args.push(["-i"]);
                args.path(image);
            }
            Visual::MotionClip { clips } => {
                for clip in clips {
                    args.push(["-i"]);
                    args.path(clip);
                }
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
    for effect in &timeline.sound_effects {
        args.push(["-i"]);
        args.path(&effect.path);
    }

    args.push(["-filter_complex", &filter_graph(timeline, captions)]);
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

/// The `-filter_complex` graph: every Scene's visual with its motion,
/// concatenated and captioned into `[v]`; voices delayed to their start and
/// mixed over a silent base track, with the music ducked under them and the
/// Sound Effects at their moments, into `[a]`.
fn filter_graph(timeline: &Timeline, captions: Option<&Path>) -> String {
    let (width, height, fps) = (timeline.width, timeline.height, timeline.fps);
    let scenes = timeline.scenes.len();
    let mut graph = Vec::new();
    // The next input of a Scene visual, in the order `arguments` adds them.
    let mut input = 0;
    for (index, scene) in timeline.scenes.iter().enumerate() {
        let frames = frames(scene.duration, fps);
        match &scene.visual {
            Visual::AnimatedStill { motion, .. } => {
                graph.push(motion::scene_filter(
                    input,
                    index,
                    *motion,
                    frames,
                    (width, height, fps),
                ));
                input += 1;
            }
            Visual::MotionClip { clips } => {
                graph.push(clip_filter(
                    input,
                    clips.len(),
                    index,
                    frames,
                    scene.duration,
                    (width, height, fps),
                ));
                input += clips.len();
            }
        }
    }
    let labels: String = (0..scenes).map(|index| format!("[v{index}]")).collect();
    match captions {
        Some(script) => {
            let script =
                filter_escape(&filter_escape(&script.to_string_lossy(), "\\':"), "\\'[],;");
            graph.push(format!(
                "{labels}concat=n={scenes}:v=1:a=0[scenes];[scenes]ass=filename={script}[v]"
            ));
        }
        None => graph.push(format!("{labels}concat=n={scenes}:v=1:a=0[v]")),
    }

    let base = input;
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
    let voices = mix.len();
    let music_input = base + 1 + timeline.voices.len();
    let music = timeline.music.as_ref().map(|_| {
        format!(
            "[{music_input}:a]aresample={AUDIO_RATE},aformat=channel_layouts=stereo,\
             volume={MUSIC_VOLUME}[music]"
        )
    });
    // What is heard, mixed last: the voices (over the silent base track,
    // so the mix lasts the whole video), the music, the Sound Effects.
    let mut heard = vec!["[voices]".to_owned()];
    match music {
        Some(music) if voices > 1 => {
            // The voices, mixed, are both heard and the key that ducks the
            // music.
            graph.push(format!(
                "{}amix=inputs={voices}:duration=first:normalize=0,asplit=2[voices][key]",
                mix.concat()
            ));
            graph.push(music);
            let mix = 1.0 - timeline.ducking.remaining();
            graph.push(format!("[music][key]{DUCKING}:mix={mix:.4}[ducked]"));
            heard.push("[ducked]".into());
        }
        music => {
            if voices > 1 {
                graph.push(format!(
                    "{}amix=inputs={voices}:duration=first:normalize=0[voices]",
                    mix.concat()
                ));
            } else {
                graph.push(format!("[{base}:a]anull[voices]"));
            }
            if let Some(music) = music {
                graph.push(music);
                heard.push("[music]".into());
            }
        }
    }
    let first_effect = music_input + usize::from(timeline.music.is_some());
    for (offset, effect) in timeline.sound_effects.iter().enumerate() {
        let delay = effect.start.as_millis();
        graph.push(format!(
            "[{}:a]aresample={AUDIO_RATE},aformat=channel_layouts=stereo,\
             volume={SOUND_EFFECT_VOLUME},adelay=delays={delay}:all=1[s{offset}]",
            first_effect + offset
        ));
        heard.push(format!("[s{offset}]"));
    }
    if heard.len() == 1 {
        graph.push("[voices]anull[a]".into());
    } else {
        graph.push(format!(
            "{}amix=inputs={}:duration=first:normalize=0[a]",
            heard.concat(),
            heard.len()
        ));
    }
    graph.join(";")
}

/// The filter chain that turns inputs `first..first + clips` (the video
/// streams of one Motion Clip's files; their audio is never used) into
/// exactly `frames` frames at `width` × `height`, labelled `[v{index}]`:
/// each clip is scaled up (or down) and cropped to fill the frame at `fps`,
/// the clips play back to back, the last frame is held when they are
/// shorter than `duration`, and the rest is cut off.
fn clip_filter(
    first: usize,
    clips: usize,
    index: usize,
    frames: u32,
    duration: Duration,
    (width, height, fps): (u32, u32, u32),
) -> String {
    let mut chain = Vec::with_capacity(clips + 1);
    let mut labels = String::new();
    for offset in 0..clips {
        chain.push(format!(
            "[{}:v]scale={width}:{height}:force_original_aspect_ratio=increase:flags=lanczos,\
             crop={width}:{height},setsar=1,fps={fps},format=yuv420p[c{index}_{offset}]",
            first + offset
        ));
        labels.push_str(&format!("[c{index}_{offset}]"));
    }
    chain.push(format!(
        "{labels}concat=n={clips}:v=1:a=0,tpad=stop_mode=clone:stop_duration={},\
         trim=end_frame={frames},setpts=PTS-STARTPTS,setsar=1,format=yuv420p[v{index}]",
        seconds(duration)
    ));
    chain.join(";")
}

/// `value` with a backslash before each of `special`, as `ffmpeg` filter
/// options and graphs expect (applied once per level).
fn filter_escape(value: &str, special: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if special.contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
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
