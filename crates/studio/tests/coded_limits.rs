//! Seam 1: a coded Production can't eat the Operator's subscription, and its
//! costs are recorded honestly (spec #75, ticket #86, US 27-28, 44-45). At
//! most Scenes x 6 automatic Claude calls per Production; a Claude usage
//! limit during Visuals pauses and resumes it; Coded Scene calls are $0 on
//! the subscription (with the CLI's estimate) and real money on the API key;
//! one coded Production is in Visuals or Render at a time. Stand-in Claude
//! and Quality Check, real Postgres and real headless Chromium
//! (`CHROME_BIN`, see ENV.md).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{Harness, short_niche, studio_with};
use providers::keys::BoxFuture;
use providers::quality::{QualityChecker, QualityRequest, Verdict};
use providers::stand_in::{StandInQuality, StandInWriter};
use providers::{Billed, Capability, Cost, Provider, ProviderError, Providers};
use studio::{
    ClaudeBackend, Clock, CodedSceneState, NicheId, NicheStyle, ProductionId, ProductionStatus,
    StartProduction, Step, Studio, Usd, VisualSource,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

async fn coded_niche(studio: &Studio) -> NicheId {
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");
    niche
}

fn start(niche: NicheId, idea: &str) -> StartProduction {
    StartProduction {
        niche,
        idea: idea.into(),
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

async fn scripted() -> (Harness, StandInWriter, StandInQuality) {
    let writer = StandInWriter::new();
    let quality = StandInQuality::new();
    let harness = studio_with(Providers {
        writer: Arc::new(writer.clone()),
        quality: Arc::new(quality.clone()),
        ..Providers::stand_ins()
    })
    .await;
    (harness, writer, quality)
}

/// Runs a coded Production until it waits at the Coded Scenes gate, where
/// Visuals ends, or stops early when Claude's usage limit or the Monthly
/// Spending Limit pauses it.
/// `before_visuals` runs once, when the Production waits at
/// the Storyboard Gate (so a test can script what Visuals meets). When
/// nothing is due, time moves on an hour (a retry's backoff).
async fn work_through_visuals(harness: &Harness, id: ProductionId, before_visuals: impl FnOnce()) {
    let studio = &harness.studio;
    let mut before_visuals = Some(before_visuals);
    loop {
        let production = studio.production(id).await.unwrap().expect("exists");
        if production.claude_paused_until.is_some() {
            return;
        }
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Visuals) => return,
            (ProductionStatus::Waiting, Step::Story) => {
                studio.approve_story(id).await.expect("approved");
            }
            (ProductionStatus::Waiting, Step::Storyboard) => {
                if let Some(script) = before_visuals.take() {
                    script();
                }
                studio.approve_storyboard(id).await.expect("approved");
            }
            (ProductionStatus::Failed, _) => panic!("the Production failed: {production:?}"),
            _ => {
                if !studio.work_once().await.expect("work runs") {
                    if production.paused {
                        return; // held by the Monthly Spending Limit
                    }
                    harness.clock.advance(time::Duration::hours(1));
                }
            }
        }
    }
}

#[tokio::test]
async fn past_scenes_times_six_calls_the_remaining_scenes_become_flagged_title_cards() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    quality.find_defects_next(100, &["bingkai kosong"]);

    let id = studio.start_production(start(niche, IDEA)).await.unwrap();
    // Scene 1's first write fails four times before it works: a failed call
    // is still a call Claude made.
    work_through_visuals(&harness, id, || {
        writer
            .script()
            .fail_next(4, ProviderError::retryable("Claude lambat"));
    })
    .await;

    let scenes = studio.coded_scenes(id).await.unwrap();
    let limit = scenes.len() as u32 * 6;
    let used: u32 = scenes.iter().map(|scene| scene.calls).sum();
    assert_eq!(used, limit, "Claude is called Scenes x 6 times, no more");
    let asked = writer
        .tasks()
        .iter()
        .filter(|task| matches!(**task, "write_scene_code" | "fix_scene_code"))
        .count();
    assert_eq!(
        asked + quality.requests().len(),
        limit as usize,
        "and the stand-ins agree"
    );
    // Every Scene fails its check, so every one is a Title Card; the ones
    // the limit cut short say why and made no further call.
    let cut: Vec<_> = scenes
        .iter()
        .filter(|scene| {
            scene
                .note
                .as_deref()
                .is_some_and(|note| note.contains("batas panggilan Claude"))
        })
        .collect();
    assert!(!cut.is_empty(), "{scenes:?}");
    for scene in &scenes {
        assert_eq!(scene.state, CodedSceneState::TitleCard, "{scene:?}");
    }
    let first_cut = scenes
        .iter()
        .position(|scene| scene.note.as_deref().is_some_and(|n| n.contains("batas")))
        .unwrap();
    assert!(
        scenes[first_cut..]
            .iter()
            .all(|scene| scene.note.as_deref().is_some_and(|n| n.contains("batas")))
    );
    let production = studio.production(id).await.unwrap().unwrap();
    assert_ne!(production.status, ProductionStatus::Failed);
}

#[tokio::test]
async fn a_usage_limit_during_visuals_pauses_the_production_and_it_resumes_after_the_reset() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let resets_at = harness.clock.now() + time::Duration::hours(2);

    let id = studio.start_production(start(niche, IDEA)).await.unwrap();
    work_through_visuals(&harness, id, || {
        writer.script().fail_next(
            1,
            ProviderError::usage_limit(
                "Claude subscription usage limit reached: You've hit your session limit",
                resets_at,
            ),
        );
    })
    .await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Running);
    assert_eq!(production.step, Step::Visuals);
    assert_eq!(production.claude_paused_until, Some(resets_at));
    assert_eq!(production.error, None);
    // The call the limit turned away used no quota, so it is not counted.
    let scenes = studio.coded_scenes(id).await.unwrap();
    assert!(scenes.iter().all(|scene| scene.calls == 0), "{scenes:?}");

    // Before the reset nothing is asked of Claude.
    harness.clock.advance(time::Duration::hours(1));
    studio.work_until_idle().await.unwrap();
    assert!(quality.requests().is_empty());

    // After it, Visuals runs again on its own and ends at the gate.
    harness
        .clock
        .advance(time::Duration::hours(1) + time::Duration::seconds(1));
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Visuals)
    );
    assert_eq!(production.claude_paused_until, None);
    let scenes = studio.coded_scenes(id).await.unwrap();
    for scene in &scenes {
        assert_eq!(scene.state, CodedSceneState::Ready, "{scene:?}");
        assert_eq!(scene.calls, 2, "one to write it, one Quality Check");
    }
}

/// Puts this month's spending over a 1¢ Monthly Spending Limit.
async fn reach_spending_limit(harness: &Harness) {
    harness
        .studio
        .set_monthly_spending_limit(Usd::from_cents(1))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO spending (provider, capability, step, cost_micros, note, recorded_at) \
         VALUES ('fal', 'image', 'storyboard', 20000, 'earlier', $1)",
    )
    .bind(harness.clock.now())
    .execute(&harness.pool)
    .await
    .unwrap();
    assert!(harness.studio.monthly_spending().await.unwrap().reached);
}

#[tokio::test]
async fn on_the_subscription_coded_scene_calls_cost_nothing_and_the_spending_limit_does_not_hold_them()
 {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let estimate = Cost::from_micros(61_000);
    writer
        .script()
        .bill_as(Provider::ClaudeSubscription, Some(estimate));
    quality
        .script()
        .bill_as(Provider::ClaudeSubscription, Some(estimate));
    let niche = coded_niche(studio).await;
    // A Video Budget of 1¢ would stop a generated Production; a coded one
    // has no use for it.
    let start = StartProduction {
        video_budget: Some(Usd::from_cents(1)),
        ..start(niche, IDEA)
    };
    let id = studio.start_production(start).await.unwrap();
    common::work_to_storyboard_gate(studio, id).await;
    reach_spending_limit(&harness).await;

    work_through_visuals(&harness, id, || {}).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Visuals),
        "Visuals ran to the gate although the Monthly Spending Limit is reached: {production:?}"
    );
    let scenes = studio.coded_scenes(id).await.unwrap();
    let ledger = studio.production_spending(id).await.unwrap();
    let coded: Vec<_> = ledger
        .iter()
        .filter(|entry| entry.charge.capability == Capability::CodedScene)
        .collect();
    assert_eq!(
        coded.len(),
        scenes.len() * 2,
        "a write and a check per Scene"
    );
    for entry in &coded {
        assert_eq!(entry.charge.provider, Provider::ClaudeSubscription);
        assert_eq!(entry.charge.cost, Cost::ZERO);
        assert_eq!(entry.charge.estimate, Some(estimate));
    }
    assert_eq!(production.spent, Cost::ZERO, "estimates are not spending");
    // The estimates are shown for information (the Story's and Briefs'
    // too), kept apart from spending.
    assert!(
        studio.claude_settings().await.unwrap().estimate_this_month
            >= estimate * coded.len() as i64
    );
}

#[tokio::test]
async fn on_the_api_key_coded_scene_calls_cost_real_money_and_the_spending_limit_holds_them() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    studio
        .set_claude_backend(ClaudeBackend::ApiKey)
        .await
        .unwrap();
    let niche = coded_niche(studio).await;
    let id = studio.start_production(start(niche, IDEA)).await.unwrap();
    common::work_to_storyboard_gate(studio, id).await;
    // $0.40 a call and a $1.00 limit: the third call reaches it.
    writer.script().charge(Cost::from_micros(400_000));
    quality.script().charge(Cost::from_micros(400_000));
    studio
        .set_monthly_spending_limit(Usd::from_cents(100))
        .await
        .unwrap();

    work_through_visuals(&harness, id, || {}).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert!(production.paused, "held by the Monthly Spending Limit");
    assert_eq!(production.step, Step::Visuals);
    let ledger = studio.production_spending(id).await.unwrap();
    let coded: Vec<_> = ledger
        .iter()
        .filter(|entry| entry.charge.capability == Capability::CodedScene)
        .collect();
    assert_eq!(coded.len(), 3, "{ledger:?}");
    for entry in &coded {
        assert_eq!(entry.charge.provider, Provider::Anthropic);
        assert_eq!(entry.charge.cost, Cost::from_micros(400_000));
        assert_eq!(entry.charge.estimate, None);
    }
    assert!(studio.monthly_spending().await.unwrap().reached);
}

/// A Quality Check that takes a while and records how many ran at once.
#[derive(Clone, Default)]
struct SlowQuality {
    inner: StandInQuality,
    in_flight: Arc<AtomicUsize>,
    most_at_once: Arc<AtomicUsize>,
}

impl QualityChecker for SlowQuality {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        Box::pin(async move {
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.most_at_once.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(150)).await;
            let verdict = self.inner.check(request).await;
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            verdict
        })
    }
}

async fn work(studio: &Studio) -> Result<(), studio::Error> {
    studio.work_until_idle().await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_coded_production_waits_while_one_is_in_visuals() {
    let quality = SlowQuality::default();
    let harness = studio_with(Providers {
        quality: Arc::new(quality.clone()),
        ..Providers::stand_ins()
    })
    .await;
    let studio = harness.studio.clone();
    let niche = coded_niche(&studio).await;
    let mut ids = Vec::new();
    for idea in [IDEA, "Bus hantu jurusan Bekasi"] {
        let id = studio.start_production(start(niche, idea)).await.unwrap();
        common::work_to_storyboard_gate(&studio, id).await;
        ids.push(id);
    }
    for id in &ids {
        studio.approve_storyboard(*id).await.unwrap();
    }

    // Two workers pick up both Visuals jobs at once.
    let (a, b) = tokio::join!(work(&studio), work(&studio));
    a.unwrap();
    b.unwrap();

    assert_eq!(
        quality.most_at_once.load(Ordering::SeqCst),
        1,
        "never two Productions in Visuals at once"
    );
    let mut at_gate = 0;
    let mut waiting = Vec::new();
    for id in &ids {
        let production = studio.production(*id).await.unwrap().unwrap();
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Visuals) => at_gate += 1,
            (ProductionStatus::Running, Step::Visuals) => waiting.push(production),
            other => panic!("{other:?}: {production:?}"),
        }
    }
    assert_eq!((at_gate, waiting.len()), (1, 1), "one made it, one waits");
    let detail = waiting[0].steps[5].detail.as_deref().unwrap_or_default();
    assert!(detail.contains("Menunggu"), "{detail:?}");

    // Once the first has left Visuals, the other goes on.
    harness.clock.advance(time::Duration::minutes(5));
    work(&studio).await.unwrap();
    for id in &ids {
        let production = studio.production(*id).await.unwrap().unwrap();
        assert_eq!(
            (production.status, production.step),
            (ProductionStatus::Waiting, Step::Visuals),
            "{production:?}"
        );
    }
}
