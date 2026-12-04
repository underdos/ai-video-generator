//! Recurring Characters from the browser: the server functions behind the
//! Niche Editor's *Characters* tab (S3-01) and the plain data they
//! exchange. Studio decides; this module only translates for the browser.
//! Character References are served and uploaded at
//! [`CHARACTER_REFERENCE_ROUTE`] (an Axum route in the app).

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::niche_style::NarratorVoiceForm;
use crate::niches::NICHES_PATH;

/// The *Characters* tab of the Niche `id`.
pub fn characters_path(id: i64) -> String {
    format!("{NICHES_PATH}/{id}/characters")
}

/// `GET` serves a Recurring Character's Character Reference; `POST`
/// (multipart, field `file`) uploads a new one and redirects back to the
/// tab with `?character=<id>&upload=<UploadOutcome::code>`.
pub const CHARACTER_REFERENCE_ROUTE: &str = "/media/characters/{id}/reference";

/// Where the Character Reference of `id` is uploaded to.
pub fn reference_upload_path(id: i64) -> String {
    format!("/media/characters/{id}/reference")
}

/// The URL of the Character Reference `file` of `id`; the file name makes
/// each new reference a new URL.
pub fn reference_url(id: i64, file: &str) -> String {
    format!("/media/characters/{id}/reference?file={file}")
}

/// The multipart field an uploaded Character Reference comes in.
pub const UPLOAD_FIELD: &str = "file";

/// How an upload ended, carried back to the tab in the query string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UploadOutcome {
    Uploaded,
    Unsupported,
    TooLarge,
    Generating,
    Failed,
}

impl UploadOutcome {
    pub const ALL: [UploadOutcome; 5] = [
        UploadOutcome::Uploaded,
        UploadOutcome::Unsupported,
        UploadOutcome::TooLarge,
        UploadOutcome::Generating,
        UploadOutcome::Failed,
    ];

    pub fn code(self) -> &'static str {
        match self {
            UploadOutcome::Uploaded => "ok",
            UploadOutcome::Unsupported => "unsupported",
            UploadOutcome::TooLarge => "too-large",
            UploadOutcome::Generating => "generating",
            UploadOutcome::Failed => "failed",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|outcome| outcome.code() == code)
    }

    /// Where the browser goes back to after uploading for `character` of
    /// `niche`.
    pub fn redirect(self, niche: i64, character: i64) -> String {
        format!(
            "{}?character={character}&upload={}",
            characters_path(niche),
            self.code()
        )
    }
}

/// A Recurring Character as the tab shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterView {
    pub id: i64,
    pub name: String,
    pub look: String,
    pub role: String,
    pub voice: Option<NarratorVoiceForm>,
    /// The Character Reference's URL, once there is one.
    pub reference: Option<String>,
    pub uploaded: bool,
    pub generating: bool,
    pub reference_error: Option<String>,
    /// Videos of the Niche the Character speaks in, of all its videos.
    pub videos: u32,
    pub of_videos: u32,
}

impl CharacterView {
    /// `Muncul di 9 dari 14 video Niche ini`.
    pub fn usage(&self) -> String {
        format!(
            "Muncul di {} dari {} video Niche ini",
            self.videos, self.of_videos
        )
    }
}

/// What the tab needs to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharactersData {
    pub niche_name: String,
    /// The Niche's language code, whose voices are offered.
    pub language: String,
    pub characters: Vec<CharacterView>,
}

/// A Recurring Character as the browser edits it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterForm {
    pub name: String,
    pub look: String,
    pub role: String,
    pub voice: Option<NarratorVoiceForm>,
}

/// A field the tab marks as wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterFieldError {
    NameMissing,
    NameTooLong(usize),
    NameTaken,
    LookMissing,
    VoiceMissing,
    /// Taken by the named Recurring Character.
    VoiceTaken(String),
}

impl CharacterFieldError {
    pub fn message(&self) -> String {
        match self {
            CharacterFieldError::NameMissing => "Isi nama Character.".to_owned(),
            CharacterFieldError::NameTooLong(max) => {
                format!("Nama paling banyak {max} karakter.")
            }
            CharacterFieldError::NameTaken => {
                "Niche ini sudah punya Character dengan nama ini.".to_owned()
            }
            CharacterFieldError::LookMissing => {
                "Tulis penampilannya; Character Reference dibuat dari sini.".to_owned()
            }
            CharacterFieldError::VoiceMissing => "Pilih suara dari ElevenLabs.".to_owned(),
            CharacterFieldError::VoiceTaken(by) => {
                format!("Suara ini sudah dipakai {by}. Pilih suara lain.")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveCharacterOutcome {
    /// Saved as the Recurring Character `id`.
    Saved(i64),
    Invalid(Vec<CharacterFieldError>),
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterActionOutcome {
    Done,
    /// A Character Reference is being generated.
    Generating,
    NotFound,
}

/// *Characters*: `POST /api/niche/characters/load`. `None` when the Niche
/// `id` does not exist.
#[server(endpoint = "niche/characters/load")]
pub async fn load_characters(id: i64) -> Result<Option<CharactersData>, ServerFnError> {
    let studio = studio()?;
    let Some(niche) = studio.niche(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let characters = studio
        .recurring_characters(niche.id)
        .await
        .map_err(internal)?;
    Ok(Some(CharactersData {
        niche_name: niche.settings.name,
        language: niche.settings.language.code().to_owned(),
        characters: characters.into_iter().map(convert::to_view).collect(),
    }))
}

/// *Simpan Character*: `POST /api/niche/characters/save` (JSON). Creates
/// the Character when `character` is `None`.
#[server(endpoint = "niche/characters/save", input = Json)]
pub async fn save_character(
    niche: i64,
    character: Option<i64>,
    form: CharacterForm,
) -> Result<SaveCharacterOutcome, ServerFnError> {
    use studio::CharacterError;

    let studio = studio()?;
    let settings = convert::from_form(form);
    let result = match character {
        None => {
            studio
                .create_recurring_character(niche.into(), settings)
                .await
        }
        Some(id) => studio
            .edit_recurring_character(id.into(), settings)
            .await
            .map(|()| id.into()),
    };
    match result {
        Ok(id) => Ok(SaveCharacterOutcome::Saved(id.get())),
        Err(CharacterError::Invalid(problems)) => Ok(SaveCharacterOutcome::Invalid(
            problems.into_iter().map(convert::field_error).collect(),
        )),
        Err(CharacterError::NicheNotFound | CharacterError::NotFound) => {
            Ok(SaveCharacterOutcome::NotFound)
        }
        Err(CharacterError::Studio(error)) => Err(internal(error)),
        Err(error) => Err(ServerFnError::new(error.to_string())),
    }
}

/// *Hapus*: `POST /api/niche/characters/delete`.
#[server(endpoint = "niche/characters/delete")]
pub async fn delete_character(id: i64) -> Result<CharacterActionOutcome, ServerFnError> {
    convert::action(studio()?.delete_recurring_character(id.into()).await)
}

/// *Buat ulang*: `POST /api/niche/characters/regenerate`.
#[server(endpoint = "niche/characters/regenerate")]
pub async fn regenerate_reference(id: i64) -> Result<CharacterActionOutcome, ServerFnError> {
    convert::action(studio()?.regenerate_character_reference(id.into()).await)
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Recurring Character request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Recurring Character types and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use leptos::prelude::ServerFnError;
    use studio::{
        CharacterError, CharacterProblem, CharacterSettings, CharacterVoice, RecurringCharacter,
        ReferenceSource,
    };

    use super::{
        CharacterActionOutcome, CharacterFieldError, CharacterForm, CharacterView,
        NarratorVoiceForm, internal, reference_url,
    };

    pub fn to_view(character: RecurringCharacter) -> CharacterView {
        let id = character.id.get();
        CharacterView {
            id,
            reference: character
                .reference
                .file
                .as_deref()
                .map(|file| reference_url(id, file)),
            uploaded: character.reference.source == Some(ReferenceSource::Uploaded),
            generating: character.reference.generating,
            reference_error: character.reference.error,
            videos: character.usage.videos,
            of_videos: character.usage.of_videos,
            name: character.name,
            look: character.look,
            role: character.role,
            voice: character.voice.map(|voice| NarratorVoiceForm {
                id: voice.id,
                name: voice.name,
            }),
        }
    }

    pub fn from_form(form: CharacterForm) -> CharacterSettings {
        CharacterSettings {
            name: form.name,
            look: form.look,
            role: form.role,
            voice: form.voice.map(|voice| CharacterVoice {
                id: voice.id,
                name: voice.name,
            }),
        }
    }

    pub fn field_error(problem: CharacterProblem) -> CharacterFieldError {
        match problem {
            CharacterProblem::NameMissing => CharacterFieldError::NameMissing,
            CharacterProblem::NameTooLong { max } => CharacterFieldError::NameTooLong(max),
            CharacterProblem::NameTaken => CharacterFieldError::NameTaken,
            CharacterProblem::LookMissing => CharacterFieldError::LookMissing,
            CharacterProblem::VoiceMissing => CharacterFieldError::VoiceMissing,
            CharacterProblem::VoiceTaken { by } => CharacterFieldError::VoiceTaken(by),
        }
    }

    pub fn action(
        result: Result<(), CharacterError>,
    ) -> Result<CharacterActionOutcome, ServerFnError> {
        match result {
            Ok(()) => Ok(CharacterActionOutcome::Done),
            Err(CharacterError::Generating) => Ok(CharacterActionOutcome::Generating),
            Err(CharacterError::NotFound | CharacterError::NicheNotFound) => {
                Ok(CharacterActionOutcome::NotFound)
            }
            Err(CharacterError::Studio(error)) => Err(internal(error)),
            Err(error) => Err(ServerFnError::new(error.to_string())),
        }
    }
}
