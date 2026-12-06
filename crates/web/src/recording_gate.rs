//! The Recording Gate from the browser (S6-05, S6-06): the server functions
//! that load a Production's Lines for recording and pass the gate, the
//! route takes are uploaded to, and the plain data they exchange. Studio
//! decides; this module only translates.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The Line list of the Recording Gate (S6-05).
pub fn recording_gate_path(id: i64) -> String {
    format!("/produksi/{id}/rekaman")
}

/// The teleprompter for Line number `number` (S6-06).
pub fn teleprompter_path(id: i64, number: u32) -> String {
    format!("/produksi/{id}/rekaman/{number}")
}

/// Where a take for a Line is uploaded (multipart, field [`TAKE_FIELD`]);
/// the answer is a JSON [`TakeOutcome`].
pub const TAKE_ROUTE: &str = "/media/rekaman/{production}/{line}";

/// Where the take for `line` of `production` is uploaded.
pub fn take_upload_path(production: i64, line: i64) -> String {
    format!("/media/rekaman/{production}/{line}")
}

/// The multipart field a take comes in.
pub const TAKE_FIELD: &str = "file";

/// The largest take, as the Operator is told (and the route allows).
pub const MAX_TAKE_MB: usize = 20;

/// How a take upload ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TakeOutcome {
    /// The take is the Line's voice now.
    Recorded {
        duration_ms: u64,
        takes: u32,
        /// Its words are spread by length: it couldn't be aligned.
        timing_estimated: bool,
    },
    TooLarge,
    Unsupported,
    /// The take is silent.
    NoSound,
    /// The Production no longer waits at the Recording Gate.
    NotAtGate,
    /// The Line is voiced by TTS.
    NotRecorded,
    NotFound,
    Failed,
}

impl TakeOutcome {
    /// What the Operator is told.
    pub fn message(self) -> String {
        match self {
            TakeOutcome::Recorded {
                duration_ms,
                takes,
                timing_estimated,
            } => {
                let mut message = format!("Take {takes} tersimpan · {}", seconds(duration_ms));
                if timing_estimated {
                    message.push_str(" · timing perkiraan");
                }
                message
            }
            TakeOutcome::TooLarge => format!("File lebih dari {MAX_TAKE_MB} MB."),
            TakeOutcome::Unsupported => {
                "File ini bukan audio yang didukung (MP3, WAV, M4A, WebM, OGG, FLAC).".into()
            }
            TakeOutcome::NoSound => "Take ini tidak berisi suara. Periksa mikrofon.".into(),
            TakeOutcome::NotAtGate => "Produksi ini tidak lagi menunggu di Recording Gate.".into(),
            TakeOutcome::NotRecorded => "Line ini disuarakan TTS, tidak direkam.".into(),
            TakeOutcome::NotFound => "Line ini tidak ditemukan.".into(),
            TakeOutcome::Failed => "Take tidak bisa disimpan. Coba lagi.".into(),
        }
    }
}

/// `4.6 dtk`
pub fn seconds(ms: u64) -> String {
    format!("{:.1} dtk", ms as f64 / 1000.0)
}

/// The Recording Gate screens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingGateView {
    pub id: i64,
    /// The Production's Idea, for the crumbs.
    pub idea: String,
    pub title: String,
    pub at_gate: bool,
    /// The pipeline strip: label and step state (`done`, `waiting`, ...).
    pub pipeline: Vec<(String, String)>,
    /// `9:16` or `16:9`.
    pub aspect_ratio: String,
    /// `Suara saya`, `George`, or `Default`.
    pub narrator: String,
    pub scenes: u32,
    pub target_ms: u64,
    pub total_ms: u64,
    pub within_tolerance: bool,
    pub lines: Vec<RecordingLineView>,
}

impl RecordingGateView {
    pub fn recorded_lines(&self) -> impl Iterator<Item = &RecordingLineView> {
        self.lines.iter().filter(|line| line.recorded)
    }

    /// How many Recorded Lines have a take.
    pub fn with_take(&self) -> usize {
        self.recorded_lines()
            .filter(|line| line.take.is_some())
            .count()
    }

    /// The first Recorded Line still without a take.
    pub fn next_to_record(&self) -> Option<&RecordingLineView> {
        self.recorded_lines().find(|line| line.take.is_none())
    }

    pub fn line(&self, number: u32) -> Option<&RecordingLineView> {
        self.lines.iter().find(|line| line.number == number)
    }

    /// The Recorded Lines before and after Line `number`.
    pub fn neighbours(&self, number: u32) -> (Option<u32>, Option<u32>) {
        let previous = self
            .recorded_lines()
            .map(|line| line.number)
            .take_while(|n| *n < number)
            .last();
        let next = self
            .recorded_lines()
            .map(|line| line.number)
            .find(|n| *n > number);
        (previous, next)
    }
}

/// One Line at the Recording Gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingLineView {
    pub id: i64,
    pub number: u32,
    pub scene: u32,
    pub scene_title: String,
    pub visual_description: String,
    /// `None` = the Narrator.
    pub character: Option<String>,
    pub text: String,
    pub delivery: Option<String>,
    pub recorded: bool,
    /// `Suara saya`, `Azure · Ardi`, `ElevenLabs · George`.
    pub voice_label: String,
    pub target_ms: u64,
    pub take: Option<TakeView>,
}

impl RecordingLineView {
    /// `Narator` or the Character's name.
    pub fn character_name(&self) -> String {
        self.character.clone().unwrap_or_else(|| "Narator".into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeView {
    /// Plays the take; changes with every new take.
    pub url: String,
    pub duration_ms: u64,
    pub takes: u32,
    /// Its words are spread by length because it couldn't be aligned
    /// ("timing perkiraan"); Captions may run a little off.
    pub timing_estimated: bool,
}

/// What the Operator is told about a take's estimated timing.
pub const TIMING_ESTIMATED_HINT: &str = "Penyelarasan kata gagal, jadi waktu tiap kata dibagi rata menurut panjangnya. \
     Caption bisa sedikit meleset; rekam ulang untuk mencoba lagi.";

/// The answer to *Lanjut ke Suara*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FinishAnswer {
    Passed,
    TakesMissing(u32),
    NotAtGate,
    NotFound,
}

impl FinishAnswer {
    pub fn message(self) -> Option<String> {
        match self {
            FinishAnswer::Passed => None,
            FinishAnswer::TakesMissing(missing) => {
                Some(format!("{missing} Line \"Suara saya\" belum direkam."))
            }
            FinishAnswer::NotAtGate => {
                Some("Produksi ini tidak lagi menunggu di Recording Gate.".into())
            }
            FinishAnswer::NotFound => Some("Produksi ini tidak ditemukan.".into()),
        }
    }
}

/// `POST /api/recording/load`. `None` when the Production `id` does not
/// exist or has no Story yet.
#[server(endpoint = "recording/load")]
pub async fn load_recording_gate(id: i64) -> Result<Option<RecordingGateView>, ServerFnError> {
    let studio = studio()?;
    let Some(gate) = studio.recording_gate(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(convert::view(gate, &production)))
}

/// *Lanjut ke Suara*: `POST /api/recording/finish`.
#[server(endpoint = "recording/finish")]
pub async fn finish_recording(id: i64) -> Result<FinishAnswer, ServerFnError> {
    use studio::RecordingGateError;

    match studio()?.finish_recording(id.into()).await {
        Ok(()) => Ok(FinishAnswer::Passed),
        Err(RecordingGateError::TakesMissing { missing }) => Ok(FinishAnswer::TakesMissing(
            u32::try_from(missing).unwrap_or(u32::MAX),
        )),
        Err(RecordingGateError::NotAtGate) => Ok(FinishAnswer::NotAtGate),
        Err(RecordingGateError::ProductionNotFound) => Ok(FinishAnswer::NotFound),
        Err(error) => Err(internal(error)),
    }
}

/// Between Studio's Recording Gate and the browser's.
#[cfg(feature = "ssr")]
pub mod convert {
    use studio::{Production, RecordingGate, RecordingGateError, RecordingLine};

    use super::{RecordingGateView, RecordingLineView, TakeOutcome, TakeView};
    use crate::niche_style::voice_provider_title;
    use crate::productions::{media_url, pipeline_strip};

    pub fn view(gate: RecordingGate, production: &Production) -> RecordingGateView {
        let within_tolerance = gate.within_tolerance();
        let mut scenes: Vec<u32> = gate.lines.iter().map(|line| line.scene).collect();
        scenes.dedup();
        RecordingGateView {
            id: gate.production.get(),
            idea: production.idea.clone(),
            title: gate.title,
            at_gate: gate.at_gate,
            pipeline: pipeline_strip(production),
            aspect_ratio: production.format.aspect_ratio.to_string(),
            narrator: gate.narrator.unwrap_or_else(|| "Default".into()),
            scenes: u32::try_from(scenes.len()).unwrap_or(0),
            target_ms: gate.target_ms,
            total_ms: gate.total_ms,
            within_tolerance,
            lines: gate
                .lines
                .into_iter()
                .map(|line| self::line(gate.production.get(), line))
                .collect(),
        }
    }

    fn line(production: i64, line: RecordingLine) -> RecordingLineView {
        let voice_label = match &line.voice {
            None => "Suara saya".to_owned(),
            Some((_, name)) if name.is_empty() => "Suara default".to_owned(),
            Some((id, name)) => format!("{} · {name}", voice_provider_title(id)),
        };
        RecordingLineView {
            id: line.id.get(),
            number: line.number,
            scene: line.scene,
            scene_title: line.scene_title,
            visual_description: line.visual_description,
            character: line.character,
            text: line.text,
            delivery: line.delivery,
            recorded: line.recorded,
            voice_label,
            target_ms: line.target_ms,
            take: line.take.map(|take| TakeView {
                // A new take gets a new URL, so no player keeps the old one.
                url: format!("{}?take={}", media_url(production, &take.key), take.takes),
                duration_ms: take.duration_ms,
                takes: take.takes,
                timing_estimated: take.timing_estimated,
            }),
        }
    }

    /// The upload route's answer to `result`.
    pub fn take_outcome(result: Result<studio::Take, RecordingGateError>) -> TakeOutcome {
        match result {
            Ok(take) => TakeOutcome::Recorded {
                duration_ms: take.duration_ms,
                takes: take.takes,
                timing_estimated: take.timing_estimated,
            },
            Err(RecordingGateError::TooLarge) => TakeOutcome::TooLarge,
            Err(RecordingGateError::UnsupportedAudio) => TakeOutcome::Unsupported,
            Err(RecordingGateError::NoSound) => TakeOutcome::NoSound,
            Err(RecordingGateError::NotAtGate) => TakeOutcome::NotAtGate,
            Err(RecordingGateError::NotRecorded) => TakeOutcome::NotRecorded,
            Err(RecordingGateError::ProductionNotFound | RecordingGateError::LineNotFound) => {
                TakeOutcome::NotFound
            }
            Err(RecordingGateError::TakesMissing { .. }) => TakeOutcome::Failed,
            Err(RecordingGateError::Studio(error)) => {
                tracing::error!(%error, "could not store a take");
                TakeOutcome::Failed
            }
        }
    }
}
