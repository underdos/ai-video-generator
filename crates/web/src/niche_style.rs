//! A Niche's style and voice from the browser: the server functions behind
//! the Niche Editor's *Gaya & Suara* tab (S1-08) and the plain data they
//! exchange. Studio decides; this module only translates for the browser.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::niches::NICHES_PATH;

/// The *Gaya & Suara* tab of the Niche `id`.
pub fn niche_style_path(id: i64) -> String {
    format!("{NICHES_PATH}/{id}/gaya-suara")
}

/// Where API keys are entered.
pub const SETTINGS_PATH: &str = "/pengaturan";

/// The tab's settings, as the browser edits them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheStyleForm {
    /// A visual style slug, e.g. `cinematic-dark`.
    pub visual_style: String,
    /// fal.ai endpoint id of the image model.
    pub image_model: String,
    pub narrator_voice: Option<NarratorVoiceForm>,
    pub captions: bool,
    /// A caption style slug, e.g. `bold-pop`.
    pub caption_style: String,
    /// Absolute path on the server; empty for none.
    pub music_folder: String,
    /// fal.ai endpoint id of the video model; empty for Animated Stills
    /// only.
    pub video_model: String,
    /// Quality Check each Scene visual.
    #[serde(default = "quality_check_on")]
    pub quality_check: bool,
    /// Motion Clip attempts before a Downgrade, 1–5.
    #[serde(default = "default_quality_check_attempts")]
    pub quality_check_attempts: u8,
}

fn quality_check_on() -> bool {
    true
}

fn default_quality_check_attempts() -> u8 {
    3
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarratorVoiceForm {
    pub id: String,
    pub name: String,
}

/// What the tab needs to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheStyleEditorData {
    pub niche_name: String,
    /// The Niche's language code (`id` or `en`), whose voices are offered.
    pub language: String,
    pub style: NicheStyleForm,
    /// `(slug, name)` of every visual style preset.
    pub visual_styles: Vec<(String, String)>,
    /// `(id, name)` of every image model.
    pub image_models: Vec<(String, String)>,
    /// `(id, name)` of every video model, after `("", ..)` for none.
    pub video_models: Vec<(String, String)>,
    /// `(slug, name)` of every caption style.
    pub caption_styles: Vec<(String, String)>,
    /// The saved music folder as it is now, if one is saved.
    pub music_library: Option<MusicFolderCheck>,
}

/// What a music folder holds, or why it is not usable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicFolderCheck {
    Usable {
        track_count: usize,
        /// `(mood, tracks)` by mood name.
        moods: Vec<(String, usize)>,
    },
    Unusable(MusicFolderProblem),
}

impl MusicFolderCheck {
    /// `38 track · mood: misterius 15, sedih 9, tegang 14`, or what is
    /// wrong with the folder.
    pub fn summary(&self) -> String {
        match self {
            MusicFolderCheck::Usable { track_count, moods } if moods.is_empty() => {
                format!("{track_count} track · tanpa tag mood")
            }
            MusicFolderCheck::Usable { track_count, moods } => {
                let moods: Vec<String> = moods
                    .iter()
                    .map(|(mood, tracks)| format!("{mood} {tracks}"))
                    .collect();
                format!("{track_count} track · mood: {}", moods.join(", "))
            }
            MusicFolderCheck::Unusable(problem) => problem.message().to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicFolderProblem {
    NotAbsolute,
    NotFound,
    NotADirectory,
    Unreadable,
    NoTracks,
}

impl MusicFolderProblem {
    pub fn message(self) -> &'static str {
        match self {
            MusicFolderProblem::NotAbsolute => {
                "Tulis path lengkap di server, diawali “/”, mis. /data/music/horror."
            }
            MusicFolderProblem::NotFound => "Folder ini tidak ada di server.",
            MusicFolderProblem::NotADirectory => "Path ini file, bukan folder.",
            MusicFolderProblem::Unreadable => "Folder ini tidak bisa dibaca oleh aplikasi.",
            MusicFolderProblem::NoTracks => {
                "Tidak ada track musik (mp3, wav, m4a, aac, ogg, opus, flac) di folder ini."
            }
        }
    }
}

/// A voice the Operator can pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
    pub description: String,
    pub preview_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NarratorVoicesOutcome {
    Listed(Vec<VoiceOption>),
    /// No ElevenLabs API key is saved yet.
    NoApiKey,
    /// ElevenLabs refused or could not be reached.
    Failed {
        retryable: bool,
    },
}

/// A field the tab marks as wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NicheStyleFieldError {
    VisualStyle,
    ImageModel,
    VideoModel,
    CaptionStyle,
    MusicFolder(MusicFolderProblem),
    QualityCheckAttempts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveNicheStyleOutcome {
    Saved,
    Invalid(Vec<NicheStyleFieldError>),
    NotFound,
}

/// *Gaya & Suara*: `POST /api/niche/style/load`. `None` when the Niche
/// `id` does not exist.
#[server(endpoint = "niche/style/load")]
pub async fn load_niche_style(id: i64) -> Result<Option<NicheStyleEditorData>, ServerFnError> {
    use studio::{CaptionStyle, IMAGE_MODELS, VIDEO_MODELS, VisualStyle};

    let studio = studio()?;
    let Some(niche) = studio.niche(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let music_library = match &niche.style.music_folder {
        Some(folder) => Some(convert::music_check(studio.music_library(folder).await)),
        None => None,
    };
    Ok(Some(NicheStyleEditorData {
        niche_name: niche.settings.name,
        language: niche.settings.language.code().to_owned(),
        style: convert::to_form(niche.style),
        visual_styles: VisualStyle::ALL
            .into_iter()
            .map(|style| (style.slug().to_owned(), style.name().to_owned()))
            .collect(),
        image_models: IMAGE_MODELS
            .into_iter()
            .map(|model| (model.id.to_owned(), model.name.to_owned()))
            .collect(),
        video_models: std::iter::once((
            String::new(),
            "Tanpa Motion Clip · Animated Still saja".to_owned(),
        ))
        .chain(
            VIDEO_MODELS
                .into_iter()
                .map(|model| (model.id.to_owned(), model.name.to_owned())),
        )
        .collect(),
        caption_styles: CaptionStyle::ALL
            .into_iter()
            .map(|style| (style.slug().to_owned(), style.name().to_owned()))
            .collect(),
        music_library,
    }))
}

/// Narrator voices from ElevenLabs: `POST /api/niche/voices`.
#[server(endpoint = "niche/voices")]
pub async fn list_narrator_voices(
    language: String,
) -> Result<NarratorVoicesOutcome, ServerFnError> {
    use studio::{Language, NarratorVoicesError};

    let language = Language::from_code(&language)
        .ok_or_else(|| ServerFnError::new("Bahasa tidak dikenal."))?;
    match studio()?.narrator_voices(language).await {
        Ok(voices) => Ok(NarratorVoicesOutcome::Listed(
            voices
                .into_iter()
                .map(|voice| VoiceOption {
                    id: voice.id,
                    name: voice.name,
                    description: voice.description,
                    preview_url: voice.preview_url,
                })
                .collect(),
        )),
        Err(NarratorVoicesError::NoApiKey) => Ok(NarratorVoicesOutcome::NoApiKey),
        Err(NarratorVoicesError::Provider(error)) => Ok(NarratorVoicesOutcome::Failed {
            retryable: error.is_retryable(),
        }),
        Err(NarratorVoicesError::Studio(error)) => Err(internal(error)),
    }
}

/// Checks a music folder before it is saved: `POST /api/niche/music-folder`.
#[server(endpoint = "niche/music-folder")]
pub async fn check_music_folder(folder: String) -> Result<MusicFolderCheck, ServerFnError> {
    let folder = std::path::PathBuf::from(folder.trim());
    Ok(convert::music_check(studio()?.music_library(&folder).await))
}

/// *Gaya & Suara*, *Simpan*: `POST /api/niche/style/save` (JSON).
#[server(endpoint = "niche/style/save", input = Json)]
pub async fn save_niche_style(
    id: i64,
    style: NicheStyleForm,
) -> Result<SaveNicheStyleOutcome, ServerFnError> {
    use studio::SaveNicheStyleError;

    let style = match convert::from_form(style) {
        Ok(style) => style,
        Err(errors) => return Ok(SaveNicheStyleOutcome::Invalid(errors)),
    };
    match studio()?.edit_niche_style(id.into(), style).await {
        Ok(()) => Ok(SaveNicheStyleOutcome::Saved),
        Err(SaveNicheStyleError::NotFound) => Ok(SaveNicheStyleOutcome::NotFound),
        Err(SaveNicheStyleError::Invalid(problems)) => Ok(SaveNicheStyleOutcome::Invalid(
            problems.into_iter().map(convert::field_error).collect(),
        )),
        Err(SaveNicheStyleError::Studio(error)) => Err(internal(error)),
    }
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Niche style request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's style types and the browser's forms.
#[cfg(feature = "ssr")]
pub(crate) mod convert {
    use std::path::PathBuf;

    use studio::{
        CaptionStyle, MusicLibrary, MusicLibraryProblem, NarratorVoice, NicheStyle,
        NicheStyleProblem, QualityCheckSettings, VisualStyle,
    };

    use super::{
        MusicFolderCheck, MusicFolderProblem, NarratorVoiceForm, NicheStyleFieldError,
        NicheStyleForm,
    };

    pub fn to_form(style: NicheStyle) -> NicheStyleForm {
        NicheStyleForm {
            visual_style: style.visual_style.slug().to_owned(),
            image_model: style.image_model,
            narrator_voice: style.narrator_voice.map(|voice| NarratorVoiceForm {
                id: voice.id,
                name: voice.name,
            }),
            captions: style.captions,
            caption_style: style.caption_style.slug().to_owned(),
            music_folder: style
                .music_folder
                .map(|folder| folder.display().to_string())
                .unwrap_or_default(),
            video_model: style.video_model.unwrap_or_default(),
            quality_check: style.quality_check.enabled,
            quality_check_attempts: style.quality_check.max_attempts,
        }
    }

    /// The style, or the fields that are not even the right kind of value
    /// (only a hand-made request sends an unknown slug).
    pub fn from_form(form: NicheStyleForm) -> Result<NicheStyle, Vec<NicheStyleFieldError>> {
        let visual_style = VisualStyle::from_slug(&form.visual_style);
        let caption_style = CaptionStyle::from_slug(&form.caption_style);
        let (Some(visual_style), Some(caption_style)) = (visual_style, caption_style) else {
            let mut errors = Vec::new();
            if visual_style.is_none() {
                errors.push(NicheStyleFieldError::VisualStyle);
            }
            if caption_style.is_none() {
                errors.push(NicheStyleFieldError::CaptionStyle);
            }
            return Err(errors);
        };
        let music_folder = form.music_folder.trim();
        let video_model = form.video_model.trim();
        Ok(NicheStyle {
            visual_style,
            image_model: form.image_model,
            narrator_voice: form
                .narrator_voice
                .filter(|voice| !voice.id.trim().is_empty())
                .map(|voice| NarratorVoice {
                    id: voice.id.trim().to_owned(),
                    name: voice.name.trim().to_owned(),
                }),
            captions: form.captions,
            caption_style,
            music_folder: (!music_folder.is_empty()).then(|| PathBuf::from(music_folder)),
            video_model: (!video_model.is_empty()).then(|| video_model.to_owned()),
            quality_check: QualityCheckSettings {
                enabled: form.quality_check,
                max_attempts: form.quality_check_attempts,
            },
        })
    }

    pub fn music_check(library: Result<MusicLibrary, MusicLibraryProblem>) -> MusicFolderCheck {
        match library {
            Ok(library) => MusicFolderCheck::Usable {
                track_count: library.track_count,
                moods: library
                    .moods
                    .into_iter()
                    .map(|mood| (mood.mood, mood.tracks))
                    .collect(),
            },
            Err(problem) => MusicFolderCheck::Unusable(music_problem(problem)),
        }
    }

    fn music_problem(problem: MusicLibraryProblem) -> MusicFolderProblem {
        match problem {
            MusicLibraryProblem::NotAbsolute => MusicFolderProblem::NotAbsolute,
            MusicLibraryProblem::NotFound => MusicFolderProblem::NotFound,
            MusicLibraryProblem::NotADirectory => MusicFolderProblem::NotADirectory,
            MusicLibraryProblem::Unreadable => MusicFolderProblem::Unreadable,
            MusicLibraryProblem::NoTracks => MusicFolderProblem::NoTracks,
        }
    }

    pub fn field_error(problem: NicheStyleProblem) -> NicheStyleFieldError {
        match problem {
            NicheStyleProblem::UnknownImageModel => NicheStyleFieldError::ImageModel,
            NicheStyleProblem::UnknownVideoModel => NicheStyleFieldError::VideoModel,
            NicheStyleProblem::QualityCheckAttemptsOutOfRange => {
                NicheStyleFieldError::QualityCheckAttempts
            }
            NicheStyleProblem::MusicFolder(problem) => {
                NicheStyleFieldError::MusicFolder(music_problem(problem))
            }
        }
    }
}
