//! The local music library (spec #1, US 77): a folder on the server that
//! Background Music is picked from by mood, when generated music is
//! unavailable or off.
//!
//! Layout: each sub-folder is a mood tag and holds that mood's tracks (at
//! any depth), e.g. `/data/music/horror/tegang/hening.mp3`. Tracks directly
//! in the folder count as tracks without a mood. Hidden files and folders
//! are ignored.

use std::path::{Path, PathBuf};

use crate::Studio;

/// File extensions (lower case) that count as music tracks.
pub const TRACK_EXTENSIONS: [&str; 8] = ["mp3", "wav", "m4a", "aac", "ogg", "oga", "opus", "flac"];

/// What a music library holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicLibrary {
    /// Every track, with or without a mood.
    pub track_count: usize,
    /// Tracks per mood tag, by mood name. Moods without tracks are left out.
    pub moods: Vec<MoodTracks>,
}

/// How many tracks carry one mood tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoodTracks {
    pub mood: String,
    pub tracks: usize,
}

/// Why a folder is not a usable music library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MusicLibraryProblem {
    #[error("the path must be absolute")]
    NotAbsolute,
    #[error("the folder does not exist")]
    NotFound,
    #[error("the path is not a folder")]
    NotADirectory,
    #[error("the folder cannot be read")]
    Unreadable,
    #[error("the folder holds no music tracks")]
    NoTracks,
}

impl Studio {
    /// Checks that `folder` is a usable music library on this server and
    /// says what it holds.
    pub async fn music_library(&self, folder: &Path) -> Result<MusicLibrary, MusicLibraryProblem> {
        let folder = folder.to_owned();
        tokio::task::spawn_blocking(move || scan(&folder))
            .await
            .unwrap_or(Err(MusicLibraryProblem::Unreadable))
    }
}

fn scan(folder: &Path) -> Result<MusicLibrary, MusicLibraryProblem> {
    if !folder.is_absolute() {
        return Err(MusicLibraryProblem::NotAbsolute);
    }
    let metadata = match std::fs::metadata(folder) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(MusicLibraryProblem::NotFound);
        }
        Err(_) => return Err(MusicLibraryProblem::Unreadable),
    };
    if !metadata.is_dir() {
        return Err(MusicLibraryProblem::NotADirectory);
    }

    let mut track_count = 0;
    let mut moods = Vec::new();
    for entry in visible_entries(folder).ok_or(MusicLibraryProblem::Unreadable)? {
        if entry.is_dir() {
            let tracks = count_tracks(&entry);
            if tracks > 0 {
                let mood = entry
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                moods.push(MoodTracks { mood, tracks });
                track_count += tracks;
            }
        } else if is_track(&entry) {
            track_count += 1;
        }
    }
    if track_count == 0 {
        return Err(MusicLibraryProblem::NoTracks);
    }
    moods.sort_by(|a, b| a.mood.cmp(&b.mood));
    Ok(MusicLibrary { track_count, moods })
}

/// Tracks under `folder`, at any depth. Unreadable sub-folders count as
/// empty.
fn count_tracks(folder: &Path) -> usize {
    visible_entries(folder)
        .unwrap_or_default()
        .iter()
        .map(|entry| {
            if entry.is_dir() {
                count_tracks(entry)
            } else {
                usize::from(is_track(entry))
            }
        })
        .sum()
}

/// The entries of `folder` whose names do not start with a dot.
fn visible_entries(folder: &Path) -> Option<Vec<PathBuf>> {
    let entries = std::fs::read_dir(folder).ok()?;
    Some(
        entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                !path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            })
            .collect(),
    )
}

fn is_track(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .map(|extension| extension.to_string_lossy().to_lowercase())
            .is_some_and(|extension| TRACK_EXTENSIONS.contains(&extension.as_str()))
}
