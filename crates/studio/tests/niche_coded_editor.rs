//! Seam 1: what the Niche editor's Sumber visual and Coded Look cards rely
//! on (spec #75, ticket #79): a Niche switched to coded and back keeps its
//! other settings, only Productions started afterwards follow the switch,
//! and a coded Niche's estimate is $0 when its voices and music are free.
//! (That a coded Niche saves without an image model and ignores its video
//! model is in `coded_scenes.rs`.) No Chromium here.

mod common;

use common::{TempDir, short_niche, studio};
use studio::coded_look;
use studio::{
    CaptionStyle, Cost, MusicMode, MusicSettings, NarratorVoice, NicheStyle, QualityCheckSettings,
    StartProduction, VisualSource, VisualStyle,
};

fn start(niche: studio::NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: "Penunggu Jembatan Ancol".into(),
        format: None,
        video_budget: None,
        dry_run: true,
        narrator_voice: None,
    }
}

/// A music library holding one track; the Library music source needs one.
fn library() -> TempDir {
    let library = TempDir::new();
    std::fs::write(library.path().join("tenang.mp3"), b"x").unwrap();
    library
}

fn narrator(id: &str) -> Option<NarratorVoice> {
    Some(NarratorVoice {
        id: id.into(),
        name: "Suara".into(),
    })
}

#[tokio::test]
async fn a_niche_switched_to_coded_and_back_keeps_its_other_settings() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let generated = NicheStyle {
        visual_style: VisualStyle::ALL[1],
        narrator_voice: narrator("azure:id-ID-ArdiNeural"),
        captions: false,
        caption_style: CaptionStyle::ALL[1],
        quality_check: QualityCheckSettings {
            enabled: true,
            max_attempts: 4,
        },
        coded_look: coded_look::presets()[2].look.clone(),
        ..NicheStyle::default()
    };
    studio
        .edit_niche_style(niche, generated.clone())
        .await
        .unwrap();

    let coded = NicheStyle {
        visual_source: VisualSource::Coded,
        ..generated.clone()
    };
    studio.edit_niche_style(niche, coded.clone()).await.unwrap();
    let saved = studio.niche(niche).await.unwrap().expect("exists").style;
    assert_eq!(saved, coded, "everything else stays as it was");

    studio
        .edit_niche_style(niche, generated.clone())
        .await
        .unwrap();
    let back = studio.niche(niche).await.unwrap().expect("exists").style;
    assert_eq!(back, generated, "switching back changes only the source");
    assert_eq!(
        back.coded_look,
        coded_look::presets()[2].look,
        "the Coded Look is kept while the Niche is generated"
    );
}

#[tokio::test]
async fn only_productions_started_after_the_switch_follow_it() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let before = studio.start_production(start(niche)).await.unwrap();

    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                coded_look: coded_look::presets()[1].look.clone(),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    let after = studio.start_production(start(niche)).await.unwrap();

    let source = |id| {
        let studio = &*studio;
        async move {
            studio
                .production(id)
                .await
                .unwrap()
                .expect("exists")
                .visual_source
        }
    };
    assert_eq!(source(before).await, VisualSource::Generated);
    assert_eq!(source(after).await, VisualSource::Coded);
}

#[tokio::test]
async fn a_coded_niche_with_azure_voices_and_library_music_costs_nothing_per_video() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let library = library();
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                narrator_voice: narrator("azure:id-ID-ArdiNeural"),
                music_folder: Some(library.path().to_owned()),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    studio
        .edit_music_settings(
            niche,
            MusicSettings {
                source: MusicMode::Library,
                ..MusicSettings::default()
            },
        )
        .await
        .unwrap();

    let estimate = studio
        .coded_estimate(niche)
        .await
        .unwrap()
        .expect("the Niche exists");
    assert_eq!(estimate.total(), Cost::ZERO);
    assert!(estimate.is_free());
}

#[tokio::test]
async fn paid_voices_and_generated_music_are_what_a_coded_video_still_costs() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let library = library();
    let coded = |voice: &str| NicheStyle {
        visual_source: VisualSource::Coded,
        narrator_voice: narrator(voice),
        music_folder: Some(library.path().to_owned()),
        ..NicheStyle::default()
    };
    let music = |source| MusicSettings {
        source,
        ..MusicSettings::default()
    };

    studio
        .edit_niche_style(niche, coded("azure:id-ID-ArdiNeural"))
        .await
        .unwrap();
    studio
        .edit_music_settings(niche, music(MusicMode::Generated))
        .await
        .unwrap();
    let generated_music = studio.coded_estimate(niche).await.unwrap().unwrap();
    assert_eq!(generated_music.voices, Cost::ZERO);
    assert!(generated_music.music > Cost::ZERO);
    assert_eq!(generated_music.total(), generated_music.music);

    studio
        .edit_niche_style(niche, coded("21m00Tcm4TlvDq8ikWAM"))
        .await
        .unwrap();
    studio
        .edit_music_settings(niche, music(MusicMode::Library))
        .await
        .unwrap();
    let eleven_labs = studio.coded_estimate(niche).await.unwrap().unwrap();
    assert!(eleven_labs.voices > Cost::ZERO);
    assert_eq!(eleven_labs.music, Cost::ZERO);
    assert!(!eleven_labs.is_free());

    // The Operator's own voice costs nothing either.
    studio
        .edit_niche_style(niche, coded("operator"))
        .await
        .unwrap();
    assert!(
        studio
            .coded_estimate(niche)
            .await
            .unwrap()
            .unwrap()
            .is_free()
    );
}

#[tokio::test]
async fn the_estimate_of_a_niche_that_does_not_exist_is_none() {
    let harness = studio().await;
    assert_eq!(
        harness.studio.coded_estimate(9_999.into()).await.unwrap(),
        None
    );
}
