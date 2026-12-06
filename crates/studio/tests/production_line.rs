//! Seam 1: at most two Productions run at once; the rest wait in line
//! (US 35, 36).

mod common;

use std::sync::Arc;

use common::{short_niche, studio, studio_with};
use providers::stand_in::{StandInImages, StandInMusic, StandInSpeech, StandInWriter};
use providers::{ProviderError, Providers};
use studio::{NicheId, ProductionId, ProductionStatus, StartProduction, Step, StepState, Studio};

fn manual(niche: NicheId, idea: &str) -> StartProduction {
    StartProduction {
        niche,
        idea: idea.into(),
        format: None,
        video_budget: None,
        dry_run: true,
        narrator_voice: None,
    }
}

async fn start_three(studio: &Studio, niche: NicheId) -> [ProductionId; 3] {
    let mut ids = Vec::new();
    for idea in [
        "Bus hantu jurusan Bekasi",
        "Rumah kosong di Menteng",
        "Penunggu Jembatan Ancol",
    ] {
        ids.push(studio.start_production(manual(niche, idea)).await.unwrap());
    }
    ids.try_into().unwrap()
}

async fn status(studio: &Studio, id: ProductionId) -> ProductionStatus {
    studio.production(id).await.unwrap().unwrap().status
}

async fn statuses(studio: &Studio, ids: &[ProductionId]) -> Vec<ProductionStatus> {
    let mut all = Vec::new();
    for id in ids {
        all.push(status(studio, *id).await);
    }
    all
}

async fn step_state(studio: &Studio, id: ProductionId, step: Step) -> StepState {
    let production = studio.production(id).await.unwrap().unwrap();
    production
        .steps
        .iter()
        .find(|progress| progress.step == step)
        .unwrap()
        .state
}

#[tokio::test]
async fn at_most_two_productions_run_at_once_and_the_third_waits_in_line() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let [first, second, third] = start_three(studio, niche).await;

    assert_eq!(
        statuses(studio, &[first, second, third]).await,
        [
            ProductionStatus::Running,
            ProductionStatus::Running,
            ProductionStatus::Queued
        ]
    );
    while studio.work_once().await.unwrap() {
        let now = statuses(studio, &[first, second, third]).await;
        let running = now
            .iter()
            .filter(|status| **status == ProductionStatus::Running)
            .count();
        assert!(running <= 2, "{now:?}");
        if now[..2] == [ProductionStatus::Running, ProductionStatus::Running] {
            assert_eq!(now[2], ProductionStatus::Queued);
            assert_eq!(
                step_state(studio, third, Step::Idea).await,
                StepState::Pending
            );
        }
    }
    // Each reached its Story Gate; the third once a place came free.
    for id in [first, second, third] {
        let production = studio.production(id).await.unwrap().unwrap();
        assert_eq!(
            (production.status, production.step),
            (ProductionStatus::Waiting, Step::Story)
        );
    }
}

#[tokio::test]
async fn a_production_approved_at_a_gate_waits_in_line_while_two_others_run() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let first = studio
        .start_production(manual(niche, "Kuntilanak di pohon beringin"))
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    let [second, third, fourth] = start_three(studio, niche).await;
    assert_eq!(status(studio, fourth).await, ProductionStatus::Queued);

    studio.approve_story(first).await.unwrap();

    assert_eq!(status(studio, first).await, ProductionStatus::Queued);
    assert_eq!(
        step_state(studio, first, Step::Voices).await,
        StepState::Pending
    );
    studio.work_until_idle().await.unwrap();
    // Places came free as the others stopped at their Story Gates; the
    // approved Production went on, in line order with the fourth.
    for id in [second, third, fourth] {
        let production = studio.production(id).await.unwrap().unwrap();
        assert_eq!(
            (production.status, production.step),
            (ProductionStatus::Waiting, Step::Story)
        );
    }
    let production = studio.production(first).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Storyboard)
    );
}

#[tokio::test]
async fn a_failed_production_gives_its_place_to_the_next_in_line() {
    let writer = StandInWriter::new();
    writer
        .script()
        .fail_next(1, ProviderError::fatal("model not available"));
    let harness = studio_with(Providers {
        writer: Arc::new(writer.clone()),
        speech: Arc::new(StandInSpeech::new()),
        azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
        images: Arc::new(StandInImages::new()),
        video: Arc::new(providers::stand_in::StandInVideo::new()),
        quality: Arc::new(providers::stand_in::StandInQuality::new()),
        music: Arc::new(StandInMusic::new()),
        sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
        aligner: Arc::new(providers::stand_in::StandInAligner::new()),
        trends: Vec::new(),
    })
    .await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let real = |idea: &str| StartProduction {
        dry_run: false,
        ..manual(niche, idea)
    };
    let first = studio.start_production(real("Satu")).await.unwrap();
    let second = studio.start_production(real("Dua")).await.unwrap();
    let third = studio.start_production(real("Tiga")).await.unwrap();

    studio.work_until_idle().await.unwrap();

    assert_eq!(
        statuses(studio, &[first, second, third]).await,
        [
            ProductionStatus::Failed,
            ProductionStatus::Waiting,
            ProductionStatus::Waiting
        ]
    );
}
