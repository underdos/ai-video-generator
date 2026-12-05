//! Seam 1: per-provider concurrency limits (spec #1, "Job queue"). However
//! many Productions run side by side, no more calls to one provider run at
//! once than its configured limit.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{short_niche, studio_with};
use providers::keys::BoxFuture;
use providers::speech::{Speech, SpeechRequest, Voiced};
use providers::stand_in::StandInSpeech;
use providers::{Billed, ProviderError, Providers};
use studio::{ProductionStatus, ProviderConcurrency, StartProduction, Step, Studio};

/// Stand-in speech that takes a while per Line and records how many Lines
/// were being voiced at once.
#[derive(Clone, Default)]
struct SlowSpeech {
    inner: StandInSpeech,
    in_flight: Arc<AtomicUsize>,
    most_at_once: Arc<AtomicUsize>,
}

impl Speech for SlowSpeech {
    fn speak<'a>(
        &'a self,
        request: &'a SpeechRequest,
    ) -> BoxFuture<'a, Result<Billed<Voiced>, ProviderError>> {
        Box::pin(async move {
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.most_at_once.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(100)).await;
            let voiced = self.inner.speak(request).await;
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            voiced
        })
    }
}

/// Runs two real Productions through voicing side by side, with
/// ElevenLabs limited to `elevenlabs` calls at once. Returns how many
/// Lines were voiced at once at most.
async fn voice_two_productions(elevenlabs: usize) -> usize {
    let speech = SlowSpeech::default();
    let harness = studio_with(Providers {
        speech: Arc::new(speech.clone()),
        ..Providers::stand_ins()
    })
    .await;
    let studio = harness
        .studio
        .clone()
        .with_provider_concurrency(ProviderConcurrency {
            elevenlabs,
            ..ProviderConcurrency::default()
        });
    let niche = short_niche(&studio).await;
    let mut ids = Vec::new();
    for idea in ["Penunggu Jembatan Ancol", "Bus hantu jurusan Bekasi"] {
        let id = studio
            .start_production(StartProduction {
                niche,
                idea: idea.into(),
                format: None,
                video_budget: None,
                dry_run: false,
                narrator_voice: None,
            })
            .await
            .unwrap();
        ids.push(id);
    }
    studio.work_until_idle().await.unwrap();
    for id in &ids {
        studio.approve_story(*id).await.unwrap();
    }

    let (a, b) = tokio::join!(work(&studio), work(&studio));
    a.unwrap();
    b.unwrap();

    for id in ids {
        let production = studio.production(id).await.unwrap().unwrap();
        assert_eq!(
            (production.status, production.step),
            (ProductionStatus::Waiting, Step::Storyboard),
            "{production:?}"
        );
    }
    speech.most_at_once.load(Ordering::SeqCst)
}

async fn work(studio: &Studio) -> Result<(), studio::Error> {
    studio.work_until_idle().await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn calls_to_one_provider_never_exceed_its_concurrency_limit() {
    assert_eq!(voice_two_productions(1).await, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn under_a_higher_limit_two_productions_call_the_provider_at_once() {
    assert_eq!(voice_two_productions(2).await, 2);
}

#[test]
fn every_paid_provider_has_a_limit_by_default() {
    let limits = ProviderConcurrency::default();
    for provider in studio::Provider::ALL {
        assert!(
            limits.limit(provider).is_some_and(|n| n >= 1),
            "{provider:?}"
        );
    }
}
