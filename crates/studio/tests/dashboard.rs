//! Seam 1: the Productions dashboard (S1-09) lists every Production with
//! its status, step, progress, and cost, counts what runs, waits, and
//! finished this month, and announces every change live (US 86, 91).

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{short_niche, studio_with};
use providers::stand_in::{StandInImages, StandInMusic, StandInSpeech, StandInWriter};
use providers::{Cost, Providers};
use studio::{
    Clock, NicheId, NicheSettings, ProductionStatus, StartProduction, Step, StepState, Studio,
};

/// Real providers (scripted stand-ins) that charge per call: Writing 2¢,
/// Speech 1¢, a still 3¢, music 5¢.
fn priced() -> Providers {
    let writer = StandInWriter::new();
    let speech = StandInSpeech::new();
    let images = StandInImages::new();
    let music = StandInMusic::new();
    writer.script().charge(Cost::from_cents(2));
    speech.script().charge(Cost::from_cents(1));
    images.script().charge(Cost::from_cents(3));
    music.script().charge(Cost::from_cents(5));
    Providers {
        writer: Arc::new(writer),
        speech: Arc::new(speech),
        azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
        images: Arc::new(images),
        video: Arc::new(providers::stand_in::StandInVideo::new()),
        quality: Arc::new(providers::stand_in::StandInQuality::new()),
        music: Arc::new(music),
        sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
        aligner: Arc::new(providers::stand_in::StandInAligner::new()),
        trends: Vec::new(),
    }
}

fn manual(niche: NicheId, idea: &str, dry_run: bool) -> StartProduction {
    StartProduction {
        niche,
        idea: idea.into(),
        format: None,
        video_budget: None,
        dry_run,
        narrator_voice: None,
    }
}

async fn second_niche(studio: &Studio) -> NicheId {
    let mut settings = NicheSettings {
        name: "Sejarah Singkat".into(),
        content_direction: "Sejarah dunia dalam satu menit.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    studio.create_niche(settings).await.unwrap()
}

#[tokio::test]
async fn the_dashboard_lists_productions_newest_first_with_step_progress_and_cost() {
    let harness = studio_with(priced()).await;
    let studio = &harness.studio;
    let horror = short_niche(studio).await;
    let history = second_niche(studio).await;
    let ancol = studio
        .start_production(manual(horror, "Penunggu Jembatan Ancol", false))
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    let rome = studio
        .start_production(manual(history, "Kenapa Romawi runtuh", true))
        .await
        .unwrap();

    let list = studio.productions(None).await.unwrap();

    assert_eq!(
        list.iter().map(|row| row.id).collect::<Vec<_>>(),
        [rome, ancol]
    );
    let (newest, story_gate) = (&list[0], &list[1]);
    assert_eq!(newest.niche_name, "Sejarah Singkat");
    assert_eq!(newest.idea, "Kenapa Romawi runtuh");
    assert!(newest.dry_run);
    assert_eq!(newest.status, ProductionStatus::Running);
    assert_eq!((newest.step, newest.steps_done), (Step::Idea, 0));
    assert_eq!(newest.spent, Cost::ZERO);
    assert_eq!(story_gate.niche_name, "Horor Urban Legend");
    assert!(!story_gate.dry_run);
    assert_eq!(story_gate.status, ProductionStatus::Waiting);
    assert_eq!(
        (
            story_gate.step,
            story_gate.step_state,
            story_gate.steps_done
        ),
        (Step::Story, StepState::Waiting, 1)
    );
    // The Story and its check, 2¢ each.
    assert_eq!(story_gate.spent, Cost::from_cents(4));
    assert_eq!(story_gate.format.duration_seconds, 15);
    assert_eq!(story_gate.thumbnail, None);

    let horror_only = studio.productions(Some(horror)).await.unwrap();
    assert_eq!(
        horror_only.iter().map(|row| row.id).collect::<Vec<_>>(),
        [ancol]
    );
}

#[tokio::test]
async fn a_production_shows_its_first_scene_still_once_the_storyboard_has_one() {
    let harness = studio_with(priced()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio
        .start_production(manual(niche, "Rumah kosong di Menteng", true))
        .await
        .unwrap();

    common::work_to_storyboard_gate(studio, id).await;

    let row = studio.productions(None).await.unwrap().remove(0);
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(row.thumbnail, storyboard.scenes[0].still);
    assert!(row.thumbnail.is_some());
}

#[tokio::test]
async fn stat_tiles_count_running_waiting_done_this_month_and_spending_this_month() {
    let harness = studio_with(priced()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let done = studio
        .start_production(manual(niche, "Bangun pagi tanpa alarm", false))
        .await
        .unwrap();
    common::work_through_gates(studio, done).await;
    let waiting = studio
        .start_production(manual(niche, "Bus hantu jurusan Bekasi", false))
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    studio
        .start_production(manual(niche, "Gunung meletus, kenapa?", true))
        .await
        .unwrap();

    let stats = studio.production_stats().await.unwrap();

    assert_eq!(stats.running, 1);
    assert_eq!(stats.running_dry_runs, 1);
    assert_eq!(stats.queued, 0);
    assert_eq!(stats.waiting, 1);
    assert_eq!(stats.waiting_at, vec![(Step::Story, 1)]);
    assert_eq!((stats.done_this_month, stats.done_last_month), (1, 0));
    let spent = studio.production(done).await.unwrap().unwrap().spent
        + studio.production(waiting).await.unwrap().unwrap().spent;
    assert!(spent > Cost::ZERO);
    assert_eq!(stats.spent_this_month, spent);

    // Next month, that Production finished last month and nothing was
    // spent yet.
    let month = harness.clock.now().month();
    while harness.clock.now().month() == month {
        harness.clock.advance(time::Duration::DAY);
    }
    let later = studio.production_stats().await.unwrap();
    assert_eq!((later.done_this_month, later.done_last_month), (0, 1));
    assert_eq!(later.spent_this_month, Cost::ZERO);
    assert_eq!((later.running, later.waiting), (1, 1));
}

#[tokio::test]
async fn every_change_to_a_production_is_announced_live() {
    let harness = studio_with(priced()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let mut updates = studio.production_updates().await.unwrap();

    let id = studio
        .start_production(manual(niche, "Kuntilanak di pohon beringin", true))
        .await
        .unwrap();
    let started = tokio::time::timeout(Duration::from_secs(10), updates.next())
        .await
        .expect("announced in time")
        .unwrap();
    assert_eq!(started, id);

    assert!(studio.work_once().await.unwrap());
    let stepped = tokio::time::timeout(Duration::from_secs(10), updates.next())
        .await
        .expect("announced in time")
        .unwrap();
    assert_eq!(stepped, id);
}
