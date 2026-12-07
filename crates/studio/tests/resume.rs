//! Seam 1: a Production survives a worker crash and failing providers.
//! Transient failures are retried with backoff up to a configurable limit,
//! a step that keeps failing fails the Production, the Operator can retry
//! it from that step, and a worker killed mid-Production resumes from where
//! it stopped. Finished work is never regenerated or charged again (US 73,
//! 92, 93).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use common::{short_niche, studio_with};
use providers::image::{ImageGenerator, ImageRequest};
use providers::stand_in::{StandInImages, StandInMusic, StandInSpeech, StandInWriter};
use providers::{Billed, BoxFuture, Cost, Media, ProviderError, Providers};
use studio::{
    Capability, ProductionId, ProductionStatus, RetryPolicy, RetryProductionError, StartProduction,
    Step, StepState, Studio,
};
use tokio::sync::Notify;

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn manual(niche: studio::NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

/// Stand-ins that each report a cost, so double charges show in the ledger.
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

/// An image provider that never answers its `hang_on`-th call (from 1), as
/// if the worker died while waiting for it, and tells the test it got
/// there. Every other call goes to the stand-in.
#[derive(Clone)]
struct HangingImages {
    inner: StandInImages,
    hang_on: u32,
    calls: Arc<AtomicU32>,
    reached: Arc<Notify>,
}

impl HangingImages {
    fn new(inner: StandInImages, hang_on: u32) -> Self {
        Self {
            inner,
            hang_on,
            calls: Arc::default(),
            reached: Arc::default(),
        }
    }
}

impl ImageGenerator for HangingImages {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        if self.calls.fetch_add(1, Ordering::SeqCst) + 1 == self.hang_on {
            self.reached.notify_one();
            return Box::pin(std::future::pending());
        }
        self.inner.generate(request)
    }

    fn quote(&self, request: &ImageRequest) -> Cost {
        self.inner.quote(request)
    }
}

/// How many ledger entries of `capability` the Production has.
async fn charges(studio: &Studio, id: ProductionId, capability: Capability) -> usize {
    studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == capability)
        .count()
}

#[tokio::test]
async fn a_worker_killed_mid_production_resumes_without_regenerating_or_recharging_finished_work() {
    let priced = Priced::new();
    // The worker dies while the second Scene's still is being made: the
    // Story and voices are finished, and so is the first still.
    let hanging = HangingImages::new(priced.images.clone(), 2);
    let harness = studio_with(Providers {
        images: Arc::new(hanging.clone()),
        ..priced.providers()
    })
    .await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche)).await.unwrap();

    let worker = {
        let studio = studio.clone();
        tokio::spawn(async move { common::work_through_gates(&studio, id).await })
    };
    hanging.reached.notified().await;
    worker.abort();
    assert!(worker.await.unwrap_err().is_cancelled());

    let crashed = studio.production(id).await.unwrap().unwrap();
    assert_eq!(crashed.status, ProductionStatus::Running);
    assert_eq!(crashed.step, Step::Storyboard);
    assert_eq!(charges(studio, id, Capability::Image).await, 1);
    let spent_before_restart = crashed.spent;

    // A restarted worker: same database, clock, and files; fresh process.
    let restarted = studio.clone().with_providers(priced.providers());
    restarted.work_until_idle().await.unwrap();
    let still_leased = restarted.production(id).await.unwrap().unwrap();
    assert_eq!(still_leased.spent, spent_before_restart);
    assert_eq!(still_leased.step, Step::Storyboard);

    // Once the dead worker's lease runs out, the step is picked up again.
    harness
        .clock
        .advance(time::Duration::try_from(studio::JOB_LEASE).unwrap() + time::Duration::MINUTE);
    common::work_through_gates(&restarted, id).await;

    let production = restarted.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let lines = restarted
        .production_voicing(id)
        .await
        .unwrap()
        .expect("voiced")
        .lines;
    let scenes = restarted
        .storyboard(id)
        .await
        .unwrap()
        .expect("drawn")
        .scenes
        .len();
    // Story, its check, and the Publish Kit were each written once.
    assert_eq!(priced.writer.script().calls(), 3);
    assert_eq!(charges(&restarted, id, Capability::Writing).await, 3);
    // Every Line was voiced once, every Scene drawn once.
    assert_eq!(priced.speech.script().calls(), lines);
    assert_eq!(
        charges(&restarted, id, Capability::Speech).await,
        lines as usize
    );
    assert_eq!(priced.images.script().calls() as usize, scenes);
    assert_eq!(charges(&restarted, id, Capability::Image).await, scenes);
    assert_eq!(charges(&restarted, id, Capability::Music).await, 1);
}

#[tokio::test]
async fn a_failed_production_is_retried_from_its_failing_step_reusing_finished_work() {
    let priced = Priced::new();
    // The second still fails for good, e.g. the image model refused it.
    priced.images.script().pass_next(1);
    priced
        .images
        .script()
        .fail_next(1, ProviderError::fatal("422: prompt rejected"));
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let failed = studio.production(id).await.unwrap().unwrap();
    assert_eq!(failed.status, ProductionStatus::Failed);
    assert_eq!(failed.step, Step::Storyboard);

    studio.retry_production(id).await.expect("retried");
    let retrying = studio.production(id).await.unwrap().unwrap();
    assert_eq!(retrying.status, ProductionStatus::Running);
    assert_eq!(retrying.step, Step::Storyboard);
    assert_eq!(retrying.error, None);
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let lines = studio.production_voicing(id).await.unwrap().unwrap().lines;
    let scenes = studio.storyboard(id).await.unwrap().unwrap().scenes.len();
    assert_eq!(priced.writer.script().calls(), 3);
    assert_eq!(priced.speech.script().calls(), lines);
    // Only the failed still was asked for again; it was never charged.
    assert_eq!(priced.images.script().calls() as usize, scenes + 1);
    assert_eq!(charges(studio, id, Capability::Image).await, scenes);
    let activity = studio.production_activity(id).await.unwrap();
    assert!(
        activity
            .iter()
            .any(|entry| entry.message.starts_with("Dicoba lagi dari")),
        "{activity:?}"
    );
}

#[tokio::test]
async fn a_step_that_keeps_failing_is_retried_up_to_the_configured_limit_then_fails() {
    let priced = Priced::new();
    priced.speech.script().fail_next(
        10,
        ProviderError::retryable("503: ElevenLabs is overloaded"),
    );
    let harness = studio_with(priced.providers()).await;
    let studio = harness.studio.clone().with_retry_policy(RetryPolicy {
        max_attempts: 3,
        first_backoff: std::time::Duration::from_secs(30),
        max_backoff: std::time::Duration::from_secs(45),
    });
    let niche = short_niche(&studio).await;
    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(&studio, id).await;
    assert_eq!(priced.speech.script().calls(), 1);

    // The first retry waits 30 s.
    harness.clock.advance(time::Duration::seconds(29));
    studio.work_until_idle().await.unwrap();
    assert_eq!(priced.speech.script().calls(), 1);
    harness.clock.advance(time::Duration::seconds(1));
    studio.work_until_idle().await.unwrap();
    assert_eq!(priced.speech.script().calls(), 2);
    let retrying = studio.production(id).await.unwrap().unwrap();
    assert_eq!(retrying.status, ProductionStatus::Running);

    // The second waits twice as long, capped at 45 s; it is the last.
    harness.clock.advance(time::Duration::seconds(45));
    studio.work_until_idle().await.unwrap();
    assert_eq!(priced.speech.script().calls(), 3);

    let failed = studio.production(id).await.unwrap().unwrap();
    assert_eq!(failed.status, ProductionStatus::Failed);
    assert_eq!(failed.step, Step::Voices);
    assert_eq!(
        failed.error.as_deref(),
        Some("503: ElevenLabs is overloaded")
    );
    let voices = failed
        .steps
        .iter()
        .find(|progress| progress.step == Step::Voices)
        .unwrap();
    assert_eq!(voices.state, StepState::Failed);
    assert_eq!(voices.retries, 2);
    assert_eq!(
        voices.detail.as_deref(),
        Some("503: ElevenLabs is overloaded")
    );
    assert!(voices.finished_at.is_some());
}

#[tokio::test]
async fn a_retry_waits_as_long_as_the_provider_asked_when_that_is_longer_than_the_backoff() {
    let priced = Priced::new();
    priced.speech.script().fail_next(
        1,
        ProviderError {
            retry_after: Some(std::time::Duration::from_secs(90)),
            ..ProviderError::retryable("429: the model's queue is full")
        },
    );
    let harness = studio_with(priced.providers()).await;
    let studio = harness.studio.clone().with_retry_policy(RetryPolicy {
        max_attempts: 3,
        first_backoff: std::time::Duration::from_secs(30),
        max_backoff: std::time::Duration::from_secs(45),
    });
    let niche = short_niche(&studio).await;
    let id = studio.start_production(manual(niche)).await.unwrap();
    common::work_through_gates(&studio, id).await;
    let first_attempt = priced.speech.script().calls();

    // Not after the 30 s backoff, but after the 90 s asked for.
    harness.clock.advance(time::Duration::seconds(89));
    studio.work_until_idle().await.unwrap();
    assert_eq!(priced.speech.script().calls(), first_attempt);
    harness.clock.advance(time::Duration::seconds(1));
    studio.work_until_idle().await.unwrap();
    assert!(priced.speech.script().calls() > first_attempt);
}

#[tokio::test]
async fn only_a_failed_production_can_be_retried() {
    let harness = studio_with(Priced::new().providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche)).await.unwrap();

    assert!(matches!(
        studio.retry_production(id).await,
        Err(RetryProductionError::NotFailed)
    ));
    common::work_through_gates(studio, id).await;
    assert!(matches!(
        studio.retry_production(id).await,
        Err(RetryProductionError::NotFailed)
    ));
    assert!(matches!(
        studio
            .retry_production(ProductionId::from(id.get() + 1000))
            .await,
        Err(RetryProductionError::ProductionNotFound)
    ));
}
