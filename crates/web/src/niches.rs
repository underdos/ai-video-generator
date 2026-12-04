//! Niches from the browser: the server functions behind the Niche list
//! (S1-05, S1-06) and the Niche Editor (S1-07), and the plain data they
//! exchange. Studio decides; this module only translates for the browser.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

/// The Niche list.
pub const NICHES_PATH: &str = "/niche";
/// The editor for a new Niche.
pub const NEW_NICHE_PATH: &str = "/niche/baru";

/// The editor for the Niche `id`.
pub fn niche_path(id: i64) -> String {
    format!("{NICHES_PATH}/{id}")
}

/// Language codes the editor offers.
pub const INDONESIAN: &str = "id";
pub const ENGLISH: &str = "en";
/// Aspect ratios the editor offers.
pub const VERTICAL: &str = "9:16";
pub const HORIZONTAL: &str = "16:9";

/// The Format duration slider's range and step, in seconds.
pub const MIN_DURATION_SECONDS: u32 = 15;
pub const MAX_DURATION_SECONDS: u32 = 180;
pub const DURATION_STEP_SECONDS: u32 = 5;
#[cfg(feature = "ssr")]
const _: () = assert!(
    MIN_DURATION_SECONDS == studio::MIN_DURATION_SECONDS
        && MAX_DURATION_SECONDS == studio::MAX_DURATION_SECONDS
);

/// One Niche on the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheCard {
    pub id: i64,
    pub name: String,
    pub content_direction: String,
    pub language: String,
    pub aspect_ratio: String,
    pub duration_seconds: u32,
}

/// The editor's *Umum* tab, as the browser edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheForm {
    pub name: String,
    pub content_direction: String,
    /// [`INDONESIAN`] or [`ENGLISH`].
    pub language: String,
    /// [`VERTICAL`] or [`HORIZONTAL`].
    pub aspect_ratio: String,
    pub duration_seconds: u32,
    pub story_template: Vec<StoryBeatForm>,
    pub avoid_list: Vec<String>,
    /// Dollars as typed, e.g. `3.00`.
    pub video_budget: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryBeatForm {
    pub name: String,
    pub description: String,
    pub optional: bool,
}

/// What the editor needs to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheEditorData {
    pub niche: NicheForm,
    /// Studio's default Story Template, for the reset option.
    pub default_story_template: Vec<StoryBeatForm>,
    /// Narration speed per language code, which sizes the Word Budget.
    pub words_per_minute: Vec<(String, u32)>,
}

impl NicheEditorData {
    /// The Word Budget of `duration_seconds` in `language`, rounded to the
    /// nearest word, as Studio computes it.
    pub fn word_budget(&self, duration_seconds: u32, language: &str) -> u32 {
        (duration_seconds * self.words_per_minute(language) + 30) / 60
    }

    pub fn words_per_minute(&self, language: &str) -> u32 {
        self.words_per_minute
            .iter()
            .find_map(|(code, rate)| (code == language).then_some(*rate))
            .unwrap_or_default()
    }
}

/// A field the editor marks as wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NicheFieldError {
    Name,
    ContentDirection,
    Language,
    AspectRatio,
    Duration,
    StoryTemplateEmpty,
    /// The beat at this index (from 0) has no name.
    StoryBeatName(usize),
    VideoBudget,
    /// Above 100 (set on the *Review Gate* tab).
    NoveltyThreshold,
    /// Idea Backlog expiry out of range (set on the *Review Gate* tab).
    IdeaBacklogDays,
    /// Music ducking level out of range (set on the *Musik & SFX* tab).
    Ducking,
    /// Music from the library only without a music library (set on the
    /// *Musik & SFX* tab).
    MusicLibrary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveNicheOutcome {
    Saved { id: i64 },
    Invalid(Vec<NicheFieldError>),
    NotFound,
}

/// `30 dtk`, `90 dtk`, `2 mnt`, `2 mnt 30`.
pub fn duration_label(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        _ if seconds < 120 => format!("{seconds} dtk"),
        (minutes, 0) => format!("{minutes} mnt"),
        (minutes, rest) => format!("{minutes} mnt {rest}"),
    }
}

/// `Bahasa Indonesia` or `English`, as the language picker shows it.
pub fn language_name(code: &str) -> &'static str {
    match code {
        ENGLISH => "English",
        _ => "Bahasa Indonesia",
    }
}

/// Niche list: `POST /api/niches`.
#[server(endpoint = "niches")]
pub async fn list_niches() -> Result<Vec<NicheCard>, ServerFnError> {
    let niches = studio()?.niches().await.map_err(internal)?;
    Ok(niches
        .into_iter()
        .map(|niche| NicheCard {
            id: niche.id.get(),
            name: niche.settings.name,
            content_direction: niche.settings.content_direction,
            language: niche.settings.language.code().to_owned(),
            aspect_ratio: niche.settings.format.aspect_ratio.to_string(),
            duration_seconds: niche.settings.format.duration_seconds,
        })
        .collect())
}

/// Niche Editor: `POST /api/niche/load`. Without `id`, a new Niche's
/// defaults; `None` when the Niche `id` does not exist.
#[server(endpoint = "niche/load")]
pub async fn load_niche(id: Option<i64>) -> Result<Option<NicheEditorData>, ServerFnError> {
    use studio::{Language, NicheSettings};

    let settings = match id {
        None => NicheSettings::default(),
        Some(id) => match studio()?.niche(id.into()).await.map_err(internal)? {
            Some(niche) => niche.settings,
            None => return Ok(None),
        },
    };
    Ok(Some(NicheEditorData {
        niche: convert::to_form(settings),
        default_story_template: convert::beats_to_form(studio::default_story_template()),
        words_per_minute: [Language::Indonesian, Language::English]
            .into_iter()
            .map(|language| (language.code().to_owned(), language.words_per_minute()))
            .collect(),
    }))
}

/// Niche Editor, *Simpan*: `POST /api/niche/save` (JSON). Creates the Niche
/// without `id`, else replaces the settings of the Niche `id`.
#[server(endpoint = "niche/save", input = Json)]
pub async fn save_niche(
    id: Option<i64>,
    niche: NicheForm,
) -> Result<SaveNicheOutcome, ServerFnError> {
    use studio::SaveNicheError;

    let settings = match convert::from_form(niche) {
        Ok(settings) => settings,
        Err(errors) => return Ok(SaveNicheOutcome::Invalid(errors)),
    };
    let studio = studio()?;
    let saved = match id {
        None => studio.create_niche(settings).await,
        Some(id) => studio
            .edit_niche(id.into(), settings)
            .await
            .map(|()| id.into()),
    };
    match saved {
        Ok(id) => Ok(SaveNicheOutcome::Saved { id: id.get() }),
        Err(SaveNicheError::NotFound) => Ok(SaveNicheOutcome::NotFound),
        Err(SaveNicheError::Invalid(problems)) => Ok(SaveNicheOutcome::Invalid(
            problems.iter().map(convert::field_error).collect(),
        )),
        Err(SaveNicheError::Studio(error)) => Err(internal(error)),
    }
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Niche request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Niche types and the browser's forms.
#[cfg(feature = "ssr")]
pub(crate) mod convert {
    use studio::{Format, Language, NicheProblem, NicheSettings, StoryBeat, Usd};

    use super::{NicheFieldError, NicheForm, StoryBeatForm};

    pub fn to_form(settings: NicheSettings) -> NicheForm {
        NicheForm {
            name: settings.name,
            content_direction: settings.content_direction,
            language: settings.language.code().to_owned(),
            aspect_ratio: settings.format.aspect_ratio.to_string(),
            duration_seconds: settings.format.duration_seconds,
            story_template: beats_to_form(settings.story_template),
            avoid_list: settings.avoid_list,
            video_budget: settings.video_budget.amount(),
        }
    }

    pub fn beats_to_form(beats: Vec<StoryBeat>) -> Vec<StoryBeatForm> {
        beats
            .into_iter()
            .map(|beat| StoryBeatForm {
                name: beat.name,
                description: beat.description,
                optional: beat.optional,
            })
            .collect()
    }

    /// The settings, or the fields that are not even the right kind of value
    /// (only a hand-made request sends an unknown language or aspect ratio).
    pub fn from_form(form: NicheForm) -> Result<NicheSettings, Vec<NicheFieldError>> {
        let language = Language::from_code(&form.language);
        let aspect_ratio = form.aspect_ratio.parse().ok();
        let (Some(language), Some(aspect_ratio)) = (language, aspect_ratio) else {
            let mut errors = Vec::new();
            if language.is_none() {
                errors.push(NicheFieldError::Language);
            }
            if aspect_ratio.is_none() {
                errors.push(NicheFieldError::AspectRatio);
            }
            return Err(errors);
        };
        // A budget that is not a dollar amount counts as $0, which Studio
        // refuses together with every other problem of the form.
        let video_budget = form.video_budget.parse::<Usd>().unwrap_or_default();
        Ok(NicheSettings {
            name: form.name,
            content_direction: form.content_direction,
            language,
            format: Format {
                aspect_ratio,
                duration_seconds: form.duration_seconds,
            },
            story_template: form
                .story_template
                .into_iter()
                .map(|beat| StoryBeat {
                    name: beat.name,
                    description: beat.description,
                    optional: beat.optional,
                })
                .collect(),
            avoid_list: form.avoid_list,
            video_budget,
        })
    }

    pub fn field_error(problem: &NicheProblem) -> NicheFieldError {
        match problem {
            NicheProblem::NameMissing => NicheFieldError::Name,
            NicheProblem::ContentDirectionMissing => NicheFieldError::ContentDirection,
            NicheProblem::DurationOutOfRange { .. } => NicheFieldError::Duration,
            NicheProblem::StoryTemplateEmpty => NicheFieldError::StoryTemplateEmpty,
            NicheProblem::StoryBeatNameMissing { index } => NicheFieldError::StoryBeatName(*index),
            NicheProblem::VideoBudgetNotPositive => NicheFieldError::VideoBudget,
            NicheProblem::NoveltyThresholdOutOfRange => NicheFieldError::NoveltyThreshold,
            NicheProblem::IdeaBacklogDaysOutOfRange { .. } => NicheFieldError::IdeaBacklogDays,
            NicheProblem::DuckingOutOfRange { .. } => NicheFieldError::Ducking,
            NicheProblem::MusicLibraryMissing => NicheFieldError::MusicLibrary,
        }
    }
}
