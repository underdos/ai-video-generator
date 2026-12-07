//! Seam 1: the Monthly Spending Limit halts all production when reached
//! (US 68), and the spending page reads the month, each Niche, each
//! provider, and each Production from the ledger (US 69).

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::stand_in::{StandInImages, StandInMusic, StandInSpeech, StandInWriter};
use providers::{Cost, Providers};
use studio::{
    Clock, NicheId, ProductionId, ProductionStatus, SetSpendingLimitError, StartProduction, Step,
    Studio, Usd,
};
use time::{Date, Time};

/// Real providers (scripted stand-ins) that charge per call: Writing 2¢,
/// Speech 1¢, a still 3¢, music 5¢.
struct Priced {
    speech: StandInSpeech,
    providers: Providers,
}

fn priced() -> Priced {
    let writer = StandInWriter::new();
    let speech = StandInSpeech::new();
    let images = StandInImages::new();
    let music = StandInMusic::new();
    writer.script().charge(Cost::from_cents(2));
    speech.script().charge(Cost::from_cents(1));
    images.script().charge(Cost::from_cents(3));
    music.script().charge(Cost::from_cents(5));
    Priced {
        speech: speech.clone(),
        providers: Providers {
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
        },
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

/// Starts a real Production and runs it to the Story Gate, where it has
/// spent 4¢ (the Story and its check).
async fn at_story_gate(studio: &Studio, niche: NicheId, idea: &str) -> ProductionId {
    let id = studio
        .start_production(manual(niche, idea, false))
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );
    id
}

/// Moves the clock to the first hour of the next calendar month (UTC).
fn into_next_month(harness: &Harness) {
    let now = harness.clock.now();
    let first_of_next = {
        let (year, month) = match now.month() {
            time::Month::December => (now.year() + 1, time::Month::January),
            month => (now.year(), month.next()),
        };
        Date::from_calendar_date(year, month, 1)
            .unwrap()
            .with_time(Time::from_hms(1, 0, 0).unwrap())
            .assume_utc()
    };
    harness.clock.advance(first_of_next - now);
}

#[tokio::test]
async fn reaching_the_monthly_spending_limit_halts_production_until_the_limit_is_raised() {
    let priced = priced();
    let harness = studio_with(priced.providers.clone()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .set_monthly_spending_limit(Usd::from_cents(4))
        .await
        .unwrap();

    let id = at_story_gate(studio, niche, "Penunggu Jembatan Ancol").await;

    let month = studio.monthly_spending().await.unwrap();
    assert_eq!(month.spent, Cost::from_cents(4));
    assert_eq!(month.limit, Usd::from_cents(4));
    assert!(month.reached);

    // The Operator can still answer the gate, but the next step does not run.
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let paused = studio.production(id).await.unwrap().unwrap();
    assert_eq!(paused.step, Step::Recording);
    assert!(paused.paused, "paused by the Monthly Spending Limit");
    assert_eq!(paused.spent, Cost::from_cents(4));
    assert!(priced.speech.spoken().is_empty(), "no Line was voiced");
    let row = &studio.productions(None).await.unwrap()[0];
    assert!(row.paused);

    studio
        .set_monthly_spending_limit(Usd::from_cents(500))
        .await
        .unwrap();
    assert!(!studio.monthly_spending().await.unwrap().reached);
    assert!(!studio.production(id).await.unwrap().unwrap().paused);
    common::work_through_gates(studio, id).await;
    let done = studio.production(id).await.unwrap().unwrap();
    assert_eq!(done.status, ProductionStatus::Done);
}

#[tokio::test]
async fn the_limit_is_exact_a_step_of_many_paid_calls_stops_when_it_is_reached() {
    let priced = priced();
    let harness = studio_with(priced.providers.clone()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    // The Story and its check cost 4¢; each Line voiced costs 1¢.
    studio
        .set_monthly_spending_limit(Usd::from_cents(6))
        .await
        .unwrap();
    let id = at_story_gate(studio, niche, "Penunggu Jembatan Ancol").await;

    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let held = studio.production(id).await.unwrap().unwrap();
    assert_eq!(held.step, Step::Voices);
    assert_eq!(held.status, ProductionStatus::Running, "held, not failed");
    assert!(held.paused, "paused by the Monthly Spending Limit");
    assert_eq!(held.spent, Cost::from_cents(6));
    assert_eq!(priced.speech.spoken().len(), 2, "two Lines, then the halt");
    let month = studio.monthly_spending().await.unwrap();
    assert_eq!(month.spent, Cost::from_cents(6), "not a cent over");

    studio
        .set_monthly_spending_limit(Usd::from_cents(500))
        .await
        .unwrap();
    common::work_through_gates(studio, id).await;
    let done = studio.production(id).await.unwrap().unwrap();
    assert_eq!(done.status, ProductionStatus::Done);
    let voices = done.steps.iter().find(|s| s.step == Step::Voices).unwrap();
    assert_eq!(voices.retries, 0, "the halt is not a failure");
}

#[tokio::test]
async fn a_new_month_lifts_the_halt() {
    let priced = priced();
    let harness = studio_with(priced.providers.clone()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .set_monthly_spending_limit(Usd::from_cents(4))
        .await
        .unwrap();
    let id = at_story_gate(studio, niche, "Bus hantu jurusan Bekasi").await;
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    assert!(studio.production(id).await.unwrap().unwrap().paused);

    into_next_month(&harness);

    let month = studio.monthly_spending().await.unwrap();
    assert_eq!(month.spent, Cost::ZERO);
    assert!(!month.reached);
    studio.work_until_idle().await.unwrap();
    let voiced = studio.production(id).await.unwrap().unwrap();
    assert_ne!(voiced.step, Step::Voices, "voicing ran in the new month");
    assert!(!priced.speech.spoken().is_empty());
    // It runs until the new month's spending reaches the limit again.
    assert!(studio.monthly_spending().await.unwrap().spent > Cost::ZERO);
}

#[tokio::test]
async fn dry_runs_spend_nothing_so_they_keep_running_when_the_limit_is_reached() {
    let priced = priced();
    let harness = studio_with(priced.providers.clone()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .set_monthly_spending_limit(Usd::from_cents(4))
        .await
        .unwrap();
    at_story_gate(studio, niche, "Rumah kosong di Menteng").await;
    assert!(studio.monthly_spending().await.unwrap().reached);

    let dry_run = studio
        .start_production(manual(niche, "Kenapa Romawi runtuh", true))
        .await
        .unwrap();
    common::work_through_gates(studio, dry_run).await;

    let done = studio.production(dry_run).await.unwrap().unwrap();
    assert_eq!(done.status, ProductionStatus::Done);
    assert!(!done.paused);
}

#[tokio::test]
async fn the_limit_must_be_a_positive_amount() {
    let harness = studio_with(priced().providers).await;
    let studio = &harness.studio;
    let before = studio.monthly_spending().await.unwrap().limit;

    for amount in [0, -100] {
        let error = studio
            .set_monthly_spending_limit(Usd::from_cents(amount))
            .await
            .unwrap_err();
        assert!(matches!(error, SetSpendingLimitError::NotPositive));
    }
    assert_eq!(studio.monthly_spending().await.unwrap().limit, before);
}

#[tokio::test]
async fn the_spending_report_breaks_this_months_spending_down_by_niche_provider_and_production() {
    let harness = studio_with(priced().providers).await;
    let studio = &harness.studio;
    let horror = short_niche(studio).await;
    let mut settings = studio::NicheSettings {
        name: "Sejarah Singkat".into(),
        content_direction: "Sejarah dunia dalam satu menit.".into(),
        ..studio::NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let history = studio.create_niche(settings).await.unwrap();
    // Last month's spending is not this month's.
    at_story_gate(studio, horror, "Kuntilanak di Kalibata").await;
    into_next_month(&harness);

    let ancol = at_story_gate(studio, horror, "Penunggu Jembatan Ancol").await;
    let rome = at_story_gate(studio, history, "Kenapa Romawi runtuh").await;
    let cleopatra = at_story_gate(studio, history, "Cleopatra bukan orang Mesir?").await;
    let dry_run = studio
        .start_production(manual(horror, "Rumah kosong di Menteng", true))
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    assert!(studio.production(dry_run).await.unwrap().is_some());

    let report = studio.spending_report().await.unwrap();

    assert_eq!(report.month.spent, Cost::from_cents(12));
    assert_eq!(
        report.month.limit,
        Usd::from_cents(15_000),
        "the default limit"
    );
    assert!(!report.month.reached);
    assert_eq!(
        report
            .per_niche
            .iter()
            .map(|niche| (niche.name.as_str(), niche.spent, niche.productions))
            .collect::<Vec<_>>(),
        [
            ("Sejarah Singkat", Cost::from_cents(8), 2),
            ("Horor Urban Legend", Cost::from_cents(4), 1),
        ]
    );
    assert_eq!(
        report.per_provider,
        [
            (studio::Provider::Anthropic, Cost::from_cents(12)),
            (studio::Provider::Fal, Cost::ZERO),
            (studio::Provider::Google, Cost::ZERO),
            (studio::Provider::Runware, Cost::ZERO),
            (studio::Provider::ElevenLabs, Cost::ZERO),
            (studio::Provider::AzureSpeech, Cost::ZERO),
            (studio::Provider::YouTube, Cost::ZERO),
        ]
    );
    assert_eq!(
        report
            .top_productions
            .iter()
            .map(|row| (row.id, row.niche_name.as_str(), row.spent))
            .collect::<Vec<_>>(),
        [
            (cleopatra, "Sejarah Singkat", Cost::from_cents(4)),
            (rome, "Sejarah Singkat", Cost::from_cents(4)),
            (ancol, "Horor Urban Legend", Cost::from_cents(4)),
        ]
    );
    assert_eq!(
        report.top_productions[0].idea,
        "Cleopatra bukan orang Mesir?"
    );
    assert_eq!(report.top_productions[0].video_budget, Usd::from_cents(300));
}
