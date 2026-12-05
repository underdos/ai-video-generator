//! The local music library a Niche picks Background Music from (spec #1,
//! US 77): its folder is validated, and its track count and mood tags are
//! shown. A mood tag is the name of the sub-folder a track sits in.

use std::path::{Path, PathBuf};

use db::testing::TestDb;
use studio::{
    MoodTracks, MusicLibraryProblem, NicheSettings, NicheStyle, NicheStyleProblem,
    SaveNicheStyleError, Studio,
};

async fn studio() -> (TestDb, Studio) {
    let (test_db, pool) = TestDb::migrated().await;
    (test_db, Studio::new(pool))
}

/// A throwaway folder, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("music-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    /// Creates the file `relative` (and its folders) with a few bytes.
    fn file(&self, relative: &str) -> &Self {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"ID3").unwrap();
        self
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mood(mood: &str, tracks: usize) -> MoodTracks {
    MoodTracks {
        mood: mood.into(),
        tracks,
    }
}

#[tokio::test]
async fn the_library_counts_its_tracks_by_mood() {
    let (_db, studio) = studio().await;
    let library = Folder::new();
    library
        .file("tegang/hening.mp3")
        .file("tegang/langkah.WAV")
        .file("tegang/arsip/ketukan.ogg")
        .file("misterius/kabut.m4a")
        .file("sedih/hujan.flac")
        .file("sedih/catatan.txt")
        .file("sedih/.cover.mp3")
        .file("tanpa-mood.mp3")
        .file("README.md");
    std::fs::create_dir_all(library.path().join("kosong")).unwrap();

    let summary = studio.music_library(library.path()).await.unwrap();

    assert_eq!(summary.track_count, 6);
    assert_eq!(
        summary.moods,
        vec![mood("misterius", 1), mood("sedih", 1), mood("tegang", 3)]
    );
}

#[tokio::test]
async fn a_folder_that_is_not_a_usable_library_is_refused() {
    let (_db, studio) = studio().await;
    let empty = Folder::new();
    empty.file("tegang/catatan.txt");
    let missing = empty.path().join("tidak-ada");
    let file = empty.path().join("tegang/catatan.txt");

    let problem = |path: &Path| {
        let studio = studio.clone();
        let path = path.to_owned();
        async move { studio.music_library(&path).await.unwrap_err() }
    };

    assert_eq!(problem(&missing).await, MusicLibraryProblem::NotFound);
    assert_eq!(problem(&file).await, MusicLibraryProblem::NotADirectory);
    assert_eq!(
        problem(Path::new("data/music")).await,
        MusicLibraryProblem::NotAbsolute
    );
    assert_eq!(problem(empty.path()).await, MusicLibraryProblem::NoTracks);
}

#[tokio::test]
async fn a_niche_stores_only_a_usable_music_library() {
    let (_db, studio) = studio().await;
    let id = studio
        .create_niche(NicheSettings {
            name: "Horor Urban Legend".into(),
            content_direction: "Kisah horor Indonesia.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    let library = Folder::new();
    library.file("tegang/hening.mp3");
    let usable = NicheStyle {
        music_folder: Some(library.path().to_owned()),
        ..NicheStyle::default()
    };

    studio.edit_niche_style(id, usable.clone()).await.unwrap();
    let refused = studio
        .edit_niche_style(
            id,
            NicheStyle {
                music_folder: Some(library.path().join("tidak-ada")),
                ..NicheStyle::default()
            },
        )
        .await;

    match refused {
        Err(SaveNicheStyleError::Invalid(problems)) => assert_eq!(
            problems,
            vec![NicheStyleProblem::MusicFolder(
                MusicLibraryProblem::NotFound
            )]
        ),
        other => panic!("expected the music folder to be refused, got {other:?}"),
    }
    assert_eq!(studio.niche(id).await.unwrap().unwrap().style, usable);
}
