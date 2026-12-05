//! Seam 1: Background Music per Niche (spec #1, US 76-78). The Operator
//! picks where the music comes from (generated with the library as the
//! fallback, generated only, or the library only) and how far it is
//! lowered under the Lines. Generated music follows the Story's mood and
//! is charged to the ledger; library music costs nothing.

mod common;

use std::path::Path;
use std::process::Command;

use common::{TempDir, short_niche, studio_with};
use providers::stand_in::StandInMusic;
use providers::{Capability, Cost, ProviderError, Providers};
use studio::{
    Ducking, Format, MusicMode, MusicOrigin, MusicSettings, NicheId, NicheProblem, NicheStyle,
    ProductionStatus, RetryPolicy, SaveNicheError, StartProduction, Step, StepState, Studio,
    generated_music_cost,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";
/// The mood the stand-in writer gives every Story.
const STORY_MOOD: &str = "misterius";

fn manual(niche: NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

/// Stand-in providers whose music is `music`.
fn providers(music: &StandInMusic) -> Providers {
    Providers {
        music: std::sync::Arc::new(music.clone()),
        ..Providers::stand_ins()
    }
}

/// A music library holding one track, `misterius/hening.wav`.
fn library() -> TempDir {
    let library = TempDir::new();
    let track = library.path().join("misterius/hening.wav");
    std::fs::create_dir_all(track.parent().unwrap()).unwrap();
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
        .args(["-i", "sine=f=220:d=4"])
        .arg(&track)
        .status()
        .expect("ffmpeg runs");
    assert!(status.success());
    library
}

async fn use_library(studio: &Studio, niche: NicheId, folder: &Path) {
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                music_folder: Some(folder.to_owned()),
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");
}

async fn music_step_detail(studio: &Studio, id: studio::ProductionId) -> String {
    let production = studio.production(id).await.unwrap().expect("exists");
    let step = production
        .steps
        .iter()
        .find(|step| step.step == Step::Music)
        .expect("a Music step");
    assert_eq!(step.state, StepState::Done, "{production:?}");
    step.detail.clone().unwrap_or_default()
}

fn music_charges(entries: &[studio::SpendingEntry]) -> Vec<Cost> {
    entries
        .iter()
        .filter(|entry| entry.charge.capability == Capability::Music)
        .map(|entry| entry.charge.cost)
        .collect()
}

#[tokio::test]
async fn a_new_niche_generates_music_with_the_library_as_fallback_ducked_18_db() {
    let harness = studio_with(Providers::stand_ins()).await;
    let niche = short_niche(&harness.studio).await;

    let settings = harness.studio.niche(niche).await.unwrap().unwrap().music;

    assert_eq!(settings.source, MusicMode::GeneratedOrLibrary);
    assert_eq!(settings.ducking.decibels(), 18);
}

#[tokio::test]
async fn the_music_source_and_ducking_level_are_saved_per_niche() {
    let harness = studio_with(Providers::stand_ins()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let other = short_niche(studio).await;
    let library = library();
    use_library(studio, niche, library.path()).await;

    let chosen = MusicSettings {
        source: MusicMode::Library,
        ducking: Ducking::decibels_down(24),
    };
    studio.edit_music_settings(niche, chosen).await.unwrap();

    assert_eq!(studio.niche(niche).await.unwrap().unwrap().music, chosen);
    assert_eq!(
        studio.niche(other).await.unwrap().unwrap().music,
        MusicSettings::default()
    );
}

#[tokio::test]
async fn a_ducking_level_out_of_range_or_library_music_without_a_library_is_refused() {
    let harness = studio_with(Providers::stand_ins()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let refused = studio
        .edit_music_settings(
            niche,
            MusicSettings {
                source: MusicMode::Library,
                ducking: Ducking::decibels_down(40),
            },
        )
        .await;

    match refused {
        Err(SaveNicheError::Invalid(problems)) => assert_eq!(
            problems,
            vec![
                NicheProblem::DuckingOutOfRange {
                    min_db: 6,
                    max_db: 30
                },
                NicheProblem::MusicLibraryMissing,
            ]
        ),
        other => panic!("expected the settings to be refused, got {other:?}"),
    }
    assert_eq!(
        studio.niche(niche).await.unwrap().unwrap().music,
        MusicSettings::default()
    );
    let missing = studio
        .edit_music_settings(NicheId::from(-1), MusicSettings::default())
        .await;
    assert!(
        matches!(missing, Err(SaveNicheError::NotFound)),
        "{missing:?}"
    );
}

#[tokio::test]
async fn generated_music_follows_the_storys_mood_and_is_charged_to_the_ledger() {
    let music = StandInMusic::new();
    music.script().charge(Cost::from_micros(37_500));
    let harness = studio_with(providers(&music)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let library = library();
    use_library(studio, niche, library.path()).await;

    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let requests = music.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0].mood, STORY_MOOD);
    let seconds = f64::from(requests[0].duration_ms) / 1000.0;
    assert!(
        (13.5..=16.5).contains(&seconds),
        "the music lasts as long as the voiced Story, not {seconds}s"
    );
    let spending = studio.production_spending(id).await.unwrap();
    assert_eq!(music_charges(&spending), vec![Cost::from_micros(37_500)]);
    assert!(music_step_detail(studio, id).await.contains("dibuat AI"));

    let latest = studio.latest_music(niche).await.unwrap().expect("music");
    assert_eq!(latest.production, id);
    assert_eq!(latest.mood, STORY_MOOD);
    assert_eq!(latest.origin, Some(MusicOrigin::Generated));
    assert!(
        studio
            .production_asset(id, &latest.key)
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn library_only_music_is_never_generated_and_costs_nothing() {
    let music = StandInMusic::new();
    music.script().charge(Cost::from_micros(37_500));
    let harness = studio_with(providers(&music)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let library = library();
    use_library(studio, niche, library.path()).await;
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

    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(music.requests().is_empty(), "{:?}", music.requests());
    let spending = studio.production_spending(id).await.unwrap();
    assert!(music_charges(&spending).is_empty(), "{spending:?}");
    let detail = music_step_detail(studio, id).await;
    assert!(detail.contains("hening.wav"), "{detail:?}");
    let latest = studio.latest_music(niche).await.unwrap().expect("music");
    assert_eq!(latest.origin, Some(MusicOrigin::Library));
}

#[tokio::test]
async fn a_refused_generation_falls_back_to_the_library_for_nothing() {
    let music = StandInMusic::new();
    music
        .script()
        .fail_next(1, ProviderError::fatal("ElevenLabs refused the music"));
    let harness = studio_with(providers(&music)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let library = library();
    use_library(studio, niche, library.path()).await;

    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert_eq!(music.requests().len(), 1);
    let spending = studio.production_spending(id).await.unwrap();
    assert!(music_charges(&spending).is_empty(), "{spending:?}");
    assert!(music_step_detail(studio, id).await.contains("hening.wav"));
}

#[tokio::test]
async fn when_generation_stays_unavailable_through_its_retries_the_library_takes_over() {
    let music = StandInMusic::new();
    music
        .script()
        .fail_next(10, ProviderError::retryable("ElevenLabs is overloaded"));
    let harness = studio_with(providers(&music)).await;
    let studio = harness.studio.clone().with_retry_policy(RetryPolicy {
        max_attempts: 2,
        ..RetryPolicy::default()
    });
    let niche = short_niche(&studio).await;
    let library = library();
    use_library(&studio, niche, library.path()).await;

    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(&studio, id).await;
    harness.clock.advance(time::Duration::minutes(10));
    common::work_through_gates(&studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert_eq!(
        music.requests().len(),
        2,
        "tried, retried, then the library"
    );
    let spending = studio.production_spending(id).await.unwrap();
    assert!(music_charges(&spending).is_empty(), "{spending:?}");
    assert!(music_step_detail(&studio, id).await.contains("hening.wav"));
}

#[tokio::test]
async fn generated_only_music_fails_the_production_when_generation_is_refused() {
    let music = StandInMusic::new();
    music
        .script()
        .fail_next(1, ProviderError::fatal("ElevenLabs refused the music"));
    let harness = studio_with(providers(&music)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let library = library();
    use_library(studio, niche, library.path()).await;
    studio
        .edit_music_settings(
            niche,
            MusicSettings {
                source: MusicMode::Generated,
                ..MusicSettings::default()
            },
        )
        .await
        .unwrap();

    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Failed);
    assert_eq!(production.step, Step::Music);
    assert!(production.final_video.is_none());
    assert!(studio.latest_music(niche).await.unwrap().is_none());
}

#[test]
fn generated_music_is_estimated_at_the_list_price_for_the_niches_length() {
    let minute = Format {
        duration_seconds: 60,
        ..Format::default()
    };
    // $0.15 per minute.
    assert_eq!(generated_music_cost(minute), Cost::from_cents(15));
}
