//! A Niche's Background Music settings from the browser: the server
//! functions behind the Niche Editor's *Musik & SFX* tab (S5-01) and the
//! plain data they exchange. Studio decides; this module only translates
//! for the browser.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::niche_style::MusicFolderCheck;
use crate::niches::{NICHES_PATH, NicheFieldError};

/// The *Musik & SFX* tab of the Niche `id`.
pub fn music_settings_path(id: i64) -> String {
    format!("{NICHES_PATH}/{id}/musik")
}

/// Where the Niche's Background Music comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicModeChoice {
    /// Generated, with the music library as the fallback.
    GeneratedOrLibrary,
    /// Generated only.
    Generated,
    /// The music library only.
    Library,
}

/// The tab's settings, as the browser edits them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicSettingsForm {
    pub mode: MusicModeChoice,
    /// How many dB the music is lowered while a Line is spoken.
    pub ducking_db: u8,
}

/// The Background Music of the Niche's latest Production with music.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestMusicView {
    /// The music file's URL.
    pub src: String,
    /// `Mood: misterius · dibuat AI`.
    pub meta: String,
}

/// What the tab needs to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicEditorData {
    pub niche_name: String,
    pub form: MusicSettingsForm,
    /// What generated music costs per video of the Niche's length, e.g.
    /// `$0.04`.
    pub generated_estimate: String,
    /// The Niche's music library folder, if one is saved (on the *Gaya &
    /// Suara* tab).
    pub library_folder: Option<String>,
    /// What that folder holds now.
    pub library: Option<MusicFolderCheck>,
    pub min_ducking_db: u8,
    pub max_ducking_db: u8,
    pub latest: Option<LatestMusicView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveMusicOutcome {
    Saved,
    Invalid(Vec<NicheFieldError>),
    NotFound,
}

/// `−18 dB`.
pub fn ducking_label(decibels: u8) -> String {
    format!("−{decibels} dB")
}

#[server(endpoint = "niche/music/load")]
pub async fn load_music_settings(id: i64) -> Result<Option<MusicEditorData>, ServerFnError> {
    let studio = studio()?;
    let Some(niche) = studio.niche(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let library = match &niche.style.music_folder {
        Some(folder) => Some(crate::niche_style::convert::music_check(
            studio.music_library(folder).await,
        )),
        None => None,
    };
    let latest = studio
        .latest_music(niche.id)
        .await
        .map_err(internal)?
        .map(convert::latest);
    Ok(Some(MusicEditorData {
        niche_name: niche.settings.name,
        form: convert::to_form(niche.music),
        generated_estimate: studio::generated_music_cost(niche.settings.format).to_string(),
        library_folder: niche
            .style
            .music_folder
            .map(|folder| folder.display().to_string()),
        library,
        min_ducking_db: studio::MIN_DUCKING_DB,
        max_ducking_db: studio::MAX_DUCKING_DB,
        latest,
    }))
}

#[server(endpoint = "niche/music/save", input = Json)]
pub async fn save_music_settings(
    id: i64,
    form: MusicSettingsForm,
) -> Result<SaveMusicOutcome, ServerFnError> {
    use studio::SaveNicheError;

    match studio()?
        .edit_music_settings(id.into(), convert::from_form(&form))
        .await
    {
        Ok(()) => Ok(SaveMusicOutcome::Saved),
        Err(SaveNicheError::NotFound) => Ok(SaveMusicOutcome::NotFound),
        Err(SaveNicheError::Invalid(problems)) => Ok(SaveMusicOutcome::Invalid(
            problems
                .iter()
                .map(crate::niches::convert::field_error)
                .collect(),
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
    tracing::error!(%error, "music settings request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's music settings and the browser's form.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{Ducking, LatestMusic, MusicMode, MusicOrigin, MusicSettings};

    use super::{LatestMusicView, MusicModeChoice, MusicSettingsForm};

    pub fn to_form(settings: MusicSettings) -> MusicSettingsForm {
        MusicSettingsForm {
            mode: match settings.source {
                MusicMode::GeneratedOrLibrary => MusicModeChoice::GeneratedOrLibrary,
                MusicMode::Generated => MusicModeChoice::Generated,
                MusicMode::Library => MusicModeChoice::Library,
            },
            ducking_db: settings.ducking.decibels(),
        }
    }

    pub fn from_form(form: &MusicSettingsForm) -> MusicSettings {
        MusicSettings {
            source: match form.mode {
                MusicModeChoice::GeneratedOrLibrary => MusicMode::GeneratedOrLibrary,
                MusicModeChoice::Generated => MusicMode::Generated,
                MusicModeChoice::Library => MusicMode::Library,
            },
            ducking: Ducking::decibels_down(form.ducking_db),
        }
    }

    pub fn latest(music: LatestMusic) -> LatestMusicView {
        let origin = match music.origin {
            Some(MusicOrigin::Generated) => " · dibuat AI",
            Some(MusicOrigin::Library) => " · dari library",
            None => "",
        };
        LatestMusicView {
            src: crate::productions::media_url(music.production.get(), &music.key),
            meta: format!("Mood: {}{origin}", music.mood),
        }
    }
}
