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

/// A track picked from the library for a Story's mood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PickedTrack {
    pub path: PathBuf,
    /// The mood tag it was picked under; `None` when no tag matched the
    /// Story's mood and any track was taken.
    pub mood: Option<String>,
}

/// Picks a track from the library at `folder` for the Story's `mood`
/// (US 77): from the mood tag that matches it best, else from every
/// track. `seed` chooses among the candidates, so different Productions
/// get different tracks while one Production always gets the same one.
pub(crate) async fn pick_track(
    folder: &Path,
    mood: &str,
    seed: u64,
) -> Result<PickedTrack, MusicLibraryProblem> {
    let folder = folder.to_owned();
    let mood = mood.to_owned();
    tokio::task::spawn_blocking(move || pick(&folder, &mood, seed))
        .await
        .unwrap_or(Err(MusicLibraryProblem::Unreadable))
}

fn pick(folder: &Path, mood: &str, seed: u64) -> Result<PickedTrack, MusicLibraryProblem> {
    check_folder(folder)?;
    let mut tagged: Vec<(String, Vec<PathBuf>)> = Vec::new();
    let mut untagged = Vec::new();
    for entry in visible_entries(folder).ok_or(MusicLibraryProblem::Unreadable)? {
        if entry.is_dir() {
            let tracks = tracks(&entry);
            if !tracks.is_empty() {
                tagged.push((name(&entry), tracks));
            }
        } else if is_track(&entry) {
            untagged.push(entry);
        }
    }
    tagged.sort_by(|a, b| a.0.cmp(&b.0));

    let wanted = words(mood);
    let best = tagged
        .iter()
        .map(|(tag, tracks)| (mood_match(tag, mood, &wanted), tag, tracks))
        .filter(|(score, _, _)| *score > 0)
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(a.1)));
    let (mood, mut candidates) = match best {
        Some((_, tag, tracks)) => (Some(tag.clone()), tracks.clone()),
        None => {
            let mut all = untagged;
            all.extend(tagged.into_iter().flat_map(|(_, tracks)| tracks));
            (None, all)
        }
    };
    if candidates.is_empty() {
        return Err(MusicLibraryProblem::NoTracks);
    }
    candidates.sort();
    let index = usize::try_from(seed % candidates.len() as u64).unwrap_or_default();
    Ok(PickedTrack {
        path: candidates.swap_remove(index),
        mood,
    })
}

/// How well the mood tag `tag` fits the Story's `mood`: the whole mood
/// beats shared words; 0 is no match.
fn mood_match(tag: &str, mood: &str, wanted: &[String]) -> usize {
    if tag.trim().to_lowercase() == mood.trim().to_lowercase() {
        return usize::MAX;
    }
    words(tag)
        .iter()
        .filter(|word| wanted.contains(word))
        .count()
}

/// The lower-case words of `text`.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn check_folder(folder: &Path) -> Result<(), MusicLibraryProblem> {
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
    Ok(())
}

fn scan(folder: &Path) -> Result<MusicLibrary, MusicLibraryProblem> {
    check_folder(folder)?;
    let mut track_count = 0;
    let mut moods = Vec::new();
    for entry in visible_entries(folder).ok_or(MusicLibraryProblem::Unreadable)? {
        if entry.is_dir() {
            let tracks = tracks(&entry).len();
            if tracks > 0 {
                let mood = name(&entry);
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
fn tracks(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in visible_entries(folder).unwrap_or_default() {
        if entry.is_dir() {
            found.extend(tracks(&entry));
        } else if is_track(&entry) {
            found.push(entry);
        }
    }
    found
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
