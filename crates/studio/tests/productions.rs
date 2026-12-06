//! Seam 1: a Production runs the whole pipeline with stand-in providers and
//! real `ffmpeg`, and every provider call is charged to it (US 22, 28, 32,
//! 98, 99).

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{short_niche, studio, studio_with};
use compositor::Compositor;
use providers::stand_in::{StandInImages, StandInMusic, StandInSpeech, StandInWriter};
use providers::{Cost, ProviderError, Providers};
use studio::{
    AspectRatio, Capability, Format, NicheId, ProductionProblem, ProductionStatus, StartProduction,
    StartProductionError, Step, StepState, Usd,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn manual(niche: studio::NicheId, dry_run: bool) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run,
        narrator_voice: None,
    }
}

fn assert_near(actual: Duration, target: Duration) {
    let (actual, target) = (actual.as_secs_f64(), target.as_secs_f64());
    assert!(
        (actual - target).abs() <= target * 0.1,
        "duration {actual:.2}s is not within ±10% of {target:.2}s"
    );
}

#[tokio::test]
async fn a_dry_run_goes_through_every_step_to_a_playable_final_video() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio.start_production(manual(niche, true)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert_eq!(production.idea, IDEA);
    assert!(production.dry_run);
    let steps: Vec<Step> = production.steps.iter().map(|s| s.step).collect();
    assert_eq!(steps, Step::ALL);
    assert!(
        production.steps.iter().all(|s| s.state == StepState::Done),
        "{:?}",
        production.steps
    );

    let video = production.final_video.expect("a Final Video");
    let probe = Compositor::default().probe(&video).await.unwrap();
    assert_eq!((probe.width, probe.height), (1080, 1920));
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    assert!(probe.has_audio);
    assert_near(probe.duration, Duration::from_secs(15));
}

/// Real providers (scripted stand-ins) that each report a price per call.
struct Priced {
    writer: StandInWriter,
    speech: StandInSpeech,
    images: StandInImages,
    music: StandInMusic,
}

impl Priced {
    fn new() -> Self {
        let priced = Self {
            writer: StandInWriter::new(),
            speech: StandInSpeech::new(),
            images: StandInImages::new(),
            music: StandInMusic::new(),
        };
        priced.writer.script().charge(Cost::from_cents(2));
        priced.speech.script().charge(Cost::from_cents(1));
        priced.images.script().charge(Cost::from_cents(3));
        priced.music.script().charge(Cost::from_cents(5));
        priced
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            speech: Arc::new(self.speech.clone()),
            azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
            images: Arc::new(self.images.clone()),
            video: Arc::new(providers::stand_in::StandInVideo::new()),
            quality: Arc::new(providers::stand_in::StandInQuality::new()),
            music: Arc::new(self.music.clone()),
            sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
            aligner: Arc::new(providers::stand_in::StandInAligner::new()),
            trends: Vec::new(),
        }
    }
}

#[tokio::test]
async fn every_provider_call_is_charged_to_the_production() {
    let priced = Priced::new();
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio.start_production(manual(niche, false)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let entries = studio.production_spending(id).await.unwrap();
    let charged = |capability: Capability| {
        entries
            .iter()
            .filter(|entry| entry.charge.capability == capability)
            .map(|entry| entry.charge.cost)
            .collect::<Vec<_>>()
    };
    // Story, its check, and Publish Kit; one voice per Line; one still per
    // Scene; one music bed.
    assert_eq!(charged(Capability::Writing), vec![Cost::from_cents(2); 3]);
    let lines = priced.speech.script().calls() as usize;
    let scenes = priced.images.script().calls() as usize;
    assert!(lines >= 2 && scenes >= 2, "{lines} Lines, {scenes} Scenes");
    assert_eq!(
        charged(Capability::Speech),
        vec![Cost::from_cents(1); lines]
    );
    assert_eq!(
        charged(Capability::Image),
        vec![Cost::from_cents(3); scenes]
    );
    assert_eq!(charged(Capability::Music), vec![Cost::from_cents(5)]);
    assert!(
        entries
            .iter()
            .all(|entry| entry.charge.production_id == Some(id.get()))
    );
    assert_eq!(
        production.spent,
        entries.iter().map(|entry| entry.charge.cost).sum::<Cost>()
    );
}

#[tokio::test]
async fn a_dry_run_spends_nothing_and_never_calls_real_providers() {
    let priced = Priced::new();
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio.start_production(manual(niche, true)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert_eq!(production.spent, Cost::ZERO);
    let entries = studio.production_spending(id).await.unwrap();
    assert!(!entries.is_empty(), "stand-in calls are recorded too");
    assert!(entries.iter().all(|entry| entry.charge.cost == Cost::ZERO));
    assert_eq!(priced.writer.script().calls(), 0);
    assert_eq!(priced.speech.script().calls(), 0);
    assert_eq!(priced.images.script().calls(), 0);
    assert_eq!(priced.music.script().calls(), 0);
}

#[tokio::test]
async fn a_format_override_applies_to_this_production_only() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let format = Format {
        aspect_ratio: AspectRatio::Horizontal,
        duration_seconds: 20,
    };

    let id = studio
        .start_production(StartProduction {
            format: Some(format),
            video_budget: Some(Usd::from_cents(150)),
            ..manual(niche, true)
        })
        .await
        .unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.format, format);
    assert_eq!(production.video_budget, Usd::from_cents(150));
    let probe = Compositor::default()
        .probe(&production.final_video.expect("a Final Video"))
        .await
        .unwrap();
    assert_eq!((probe.width, probe.height), (1920, 1080));
    assert_near(probe.duration, Duration::from_secs(20));
    let niche = studio.niche(niche).await.unwrap().unwrap();
    assert_eq!(niche.settings.format.aspect_ratio, AspectRatio::Vertical);
    assert_eq!(niche.settings.format.duration_seconds, 15);
}

#[tokio::test]
async fn a_production_needs_an_idea_an_existing_niche_and_a_valid_override() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let missing_niche = studio
        .start_production(manual(NicheId::from(9999), true))
        .await;
    assert!(matches!(
        missing_niche,
        Err(StartProductionError::NicheNotFound)
    ));

    let invalid = studio
        .start_production(StartProduction {
            idea: "   ".into(),
            format: Some(Format {
                aspect_ratio: AspectRatio::Vertical,
                duration_seconds: 400,
            }),
            video_budget: Some(Usd::from_cents(0)),
            ..manual(niche, true)
        })
        .await;
    let Err(StartProductionError::Invalid(problems)) = invalid else {
        panic!("expected Invalid, got {invalid:?}");
    };
    assert_eq!(
        problems,
        vec![
            ProductionProblem::IdeaMissing,
            ProductionProblem::DurationOutOfRange {
                min_seconds: 15,
                max_seconds: 180
            },
            ProductionProblem::VideoBudgetNotPositive,
        ]
    );
}

#[tokio::test]
async fn a_transient_provider_failure_is_retried_after_a_backoff_without_paying_twice() {
    let priced = Priced::new();
    priced
        .speech
        .script()
        .fail_next(1, ProviderError::retryable("503 from the provider"));
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio.start_production(manual(niche, false)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let waiting = studio.production(id).await.unwrap().unwrap();
    assert_eq!(waiting.status, ProductionStatus::Running);
    assert_eq!(waiting.step, Step::Voices);

    harness.clock.advance(time::Duration::minutes(1));
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let voices = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Speech)
        .count();
    assert_eq!(voices as u32 + 1, priced.speech.script().calls());
}

#[tokio::test]
async fn a_fatal_provider_failure_fails_the_production_at_its_step() {
    let priced = Priced::new();
    priced
        .images
        .script()
        .fail_next(1, ProviderError::fatal("401: invalid API key"));
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio.start_production(manual(niche, false)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Failed);
    assert_eq!(production.step, Step::Storyboard);
    assert_eq!(production.error.as_deref(), Some("401: invalid API key"));
    let state = |step: Step| {
        production
            .steps
            .iter()
            .find(|progress| progress.step == step)
            .map(|progress| progress.state)
    };
    assert_eq!(state(Step::Voices), Some(StepState::Done));
    assert_eq!(state(Step::Storyboard), Some(StepState::Failed));
    assert_eq!(state(Step::Visuals), Some(StepState::Pending));
    assert!(production.final_video.is_none());
}
