//! Cleaning up a Recorded Line's take (spec #41, US 22): mixed down to
//! mono, leading and trailing silence trimmed (`silenceremove`), loudness
//! normalised to the TTS Lines' level (`loudnorm`, two passes so the gain
//! is linear and exact), and encoded in the Working File format of TTS
//! Lines (MP3).

use std::path::Path;
use std::time::Duration;

use crate::{Args, Compositor, CompositorError};

/// The integrated loudness a cleaned take is brought to, in LUFS: the
/// level spoken-word audio is mastered to online, which TTS voices come
/// close to. Unverified against live TTS Lines until #43.
pub const TAKE_LOUDNESS_LUFS: f64 = -16.0;
/// The file extension (and format) of a cleaned take, the same as the
/// TTS Lines' voices.
pub const TAKE_EXTENSION: &str = "mp3";

/// The highest true peak after normalisation, in dBTP.
const TRUE_PEAK: f64 = -1.5;
/// The loudness range allowed before `loudnorm` would compress; wide, so
/// speech gets a plain gain change.
const LOUDNESS_RANGE: f64 = 20.0;
/// Below this level counts as silence; quieter breaths and room noise
/// are trimmed.
const SILENCE_THRESHOLD: &str = "-45dB";
/// Silence left before the first and after the last sound, so no word
/// starts or ends abruptly.
const SILENCE_KEPT: &str = "0.1";
/// How long a sound must last to end the silence, so a click doesn't.
const SOUND_MIN: &str = "0.05";
/// The longest a cleanup may take; a 20 MB take takes seconds.
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(120);
/// A take measured quieter than this has no sound worth keeping.
const SILENT_LUFS: f64 = -70.0;

impl Compositor {
    /// Cleans the take `input` (any audio `ffmpeg` reads) into `output`,
    /// a mono MP3 without leading or trailing silence at
    /// [`TAKE_LOUDNESS_LUFS`], and returns its duration. The file appears
    /// only once it is complete. A take with no sound at all is refused
    /// with [`CompositorError::Silent`].
    pub async fn clean_take(
        &self,
        input: &Path,
        output: &Path,
    ) -> Result<Duration, CompositorError> {
        // Trimming and normalising in one filter graph never finishes on
        // ffmpeg 6.1 for takes of 3 s and more, so the trimmed take goes
        // through a WAV file of its own.
        let trimmed = output.with_extension("trimmed.wav");
        let result = tokio::time::timeout(
            CLEANUP_TIMEOUT,
            self.normalise_take(input, &trimmed, output),
        )
        .await
        // The timed-out ffmpeg is killed as its future drops.
        .unwrap_or(Err(CompositorError::TimedOut));
        let _ = tokio::fs::remove_file(&trimmed).await;
        result
    }

    async fn normalise_take(
        &self,
        input: &Path,
        trimmed: &Path,
        output: &Path,
    ) -> Result<Duration, CompositorError> {
        let mut args = Args::default();
        args.push(["-y", "-hide_banner", "-nostats", "-loglevel", "error", "-i"]);
        args.path(input);
        let filter = trim();
        args.push(["-map", "0:a:0", "-vn", "-af", filter.as_str()]);
        args.push(["-c:a", "pcm_s16le", "-f", "wav"]);
        args.path(trimmed);
        crate::run(&self.ffmpeg, args.0).await?;

        let measured = self.measure_take(trimmed).await?;
        let partial = output.with_extension(format!("partial.{TAKE_EXTENSION}"));
        let mut args = Args::default();
        args.push(["-y", "-hide_banner", "-nostats", "-loglevel", "error", "-i"]);
        args.path(trimmed);
        let filter = format!("{},aresample=44100", loudnorm(Some(&measured)));
        args.push(["-af", filter.as_str()]);
        args.push([
            "-ac",
            "1",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
            "-f",
            "mp3",
        ]);
        args.path(&partial);
        let result = crate::run(&self.ffmpeg, args.0).await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&partial).await;
        }
        result?;
        tokio::fs::rename(&partial, output).await?;
        match self.duration(output).await {
            Ok(duration) if !duration.is_zero() => Ok(duration),
            Ok(_) => {
                let _ = tokio::fs::remove_file(output).await;
                Err(CompositorError::Silent)
            }
            Err(error) => {
                let _ = tokio::fs::remove_file(output).await;
                Err(error)
            }
        }
    }

    /// The first `loudnorm` pass: the trimmed take's loudness.
    async fn measure_take(&self, trimmed: &Path) -> Result<Measured, CompositorError> {
        let mut args = Args::default();
        args.push(["-hide_banner", "-nostats", "-i"]);
        args.path(trimmed);
        let filter = loudnorm(None);
        args.push(["-af", filter.as_str(), "-f", "null", "-"]);
        let stderr = crate::run_for_stderr(&self.ffmpeg, args.0).await?;
        let measured = Measured::parse(&stderr)
            .ok_or_else(|| CompositorError::Probe("loudnorm measurement".into()))?;
        if !measured.input_i.is_finite() || measured.input_i < SILENT_LUFS {
            return Err(CompositorError::Silent);
        }
        Ok(measured)
    }
}

/// Mono, then the silence trimmed from the start, and from the end by
/// trimming the reversed audio's start.
fn trim() -> String {
    let remove = format!(
        "silenceremove=start_periods=1:start_duration={SOUND_MIN}:\
         start_threshold={SILENCE_THRESHOLD}:start_silence={SILENCE_KEPT}:detection=peak"
    );
    format!("aformat=channel_layouts=mono,{remove},areverse,{remove},areverse")
}

/// `loudnorm` to the take level: measuring when `measured` is `None`,
/// otherwise applying the gain those measurements call for.
fn loudnorm(measured: Option<&Measured>) -> String {
    let target = format!("loudnorm=I={TAKE_LOUDNESS_LUFS}:TP={TRUE_PEAK}:LRA={LOUDNESS_RANGE}");
    match measured {
        None => format!("{target}:print_format=json"),
        Some(m) => format!(
            "{target}:measured_I={:.2}:measured_TP={:.2}:measured_LRA={:.2}:\
             measured_thresh={:.2}:offset={:.2}:linear=true",
            m.input_i, m.input_tp, m.input_lra, m.input_thresh, m.target_offset
        ),
    }
}

/// What the measuring `loudnorm` pass printed.
#[derive(Debug, Clone, Copy)]
struct Measured {
    input_i: f64,
    input_tp: f64,
    input_lra: f64,
    input_thresh: f64,
    target_offset: f64,
}

impl Measured {
    /// Reads the JSON block `loudnorm` prints last on stderr.
    fn parse(stderr: &str) -> Option<Self> {
        let start = stderr.rfind('{')?;
        let end = start + stderr[start..].find('}')?;
        let json: serde_json::Value = serde_json::from_str(&stderr[start..=end]).ok()?;
        // Values are strings; silence measures as "-inf".
        let value = |name: &str| -> Option<f64> {
            match json.get(name)?.as_str()?.trim() {
                "-inf" => Some(f64::NEG_INFINITY),
                "inf" => Some(f64::INFINITY),
                number => number.parse().ok(),
            }
        };
        Some(Self {
            input_i: value("input_i")?,
            input_tp: value("input_tp")?,
            input_lra: value("input_lra")?,
            input_thresh: value("input_thresh")?,
            target_offset: value("target_offset")?,
        })
    }
}
