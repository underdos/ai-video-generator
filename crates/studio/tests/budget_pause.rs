//! Seam 1: the budget decision pause (spec #1, US 67). When the estimate is
//! still over the Video Budget with every Scene Downgraded, the Production
//! pauses for the Operator, even on Autopilot. The Operator raises the
//! budget for this Production only, goes back to the Story Gate to shorten
//! the Story, or cancels.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::stand_in::{
    StandInImages, StandInMusic, StandInSpeech, StandInVideo, StandInWriter,
};
use providers::{Cost, Providers};
use studio::{
    BudgetDecision, BudgetDecisionError, GateMode, NicheId, ProductionId, ProductionStatus,
    ReviewGateSettings, StartProduction, Step, StepState, StoryGateState, StoryboardGateError, Usd,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

/// Real providers (scripted stand-ins): a still costs 4 cents, a Motion
/// Clip a dollar; writing and speech cost nothing. The 15 s Niche's
/// Story has four Scenes, so its stills cost $0.16.
struct Setup {
    video: StandInVideo,
    harness: Harness,
    niche: NicheId,
}

async fn setup() -> Setup {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let video = StandInVideo::new();
    video.script().charge(Cost::from_cents(100));
    let harness = studio_with(Providers {
        writer: Arc::new(StandInWriter::new()),
        speech: Arc::new(StandInSpeech::new()),
        azure_speech: Arc::new(StandInSpeech::azure()),
        images: Arc::new(images),
        video: Arc::new(video.clone()),
        quality: Arc::new(providers::stand_in::StandInQuality::new()),
        music: Arc::new(StandInMusic::new()),
        sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
        aligner: Arc::new(providers::stand_in::StandInAligner::new()),
        trends: Vec::new(),
    })
    .await;
    let niche = short_niche(&harness.studio).await;
    Setup {
        video,
        harness,
        niche,
    }
}

impl Setup {
    fn studio(&self) -> &studio::Studio {
        &self.harness.studio
    }

    /// Starts a real Production with `budget` and runs it as far as it
    /// goes before the Storyboard Gate, approving the Story.
    async fn start(&self, budget: Usd) -> ProductionId {
        let id = self
            .studio()
            .start_production(StartProduction {
                niche: self.niche,
                idea: IDEA.into(),
                format: None,
                video_budget: Some(budget),
                dry_run: false,
                narrator_voice: None,
            })
            .await
            .unwrap();
        common::work_to_storyboard_gate(self.studio(), id).await;
        id
    }

    async fn log(&self, id: ProductionId) -> Vec<String> {
        self.studio()
            .production_activity(id)
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.message)
            .collect()
    }
}

#[tokio::test]
async fn when_downgrading_everything_cannot_meet_the_video_budget_the_production_pauses_for_a_budget_decision()
 {
    let setup = setup().await;

    // The stills alone ($0.16) are over a $0.10 Video Budget.
    let id = setup.start(Usd::from_cents(10)).await;

    let production = setup.studio().production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Storyboard),
        "{:?}",
        setup.log(id).await
    );
    let pause = production.budget_pause.expect("a budget decision pause");
    assert_eq!(pause.step, Step::Storyboard);
    assert_eq!(pause.estimate, Cost::from_cents(16));
    assert_eq!(pause.video_budget, Usd::from_cents(10));
    assert_eq!(pause.niche_budget, Usd::from_cents(300));
    assert_eq!(pause.spent, Cost::from_cents(16));
    assert_eq!((pause.motion_clips, pause.scenes), (0, 4));
    assert_eq!(pause.raise_to, Usd::from_cents(50), "the next half dollar");
    assert!(setup.video.requests().is_empty(), "no Motion Clip");
    assert!(
        setup
            .log(id)
            .await
            .iter()
            .any(|message| message.contains("keputusan biaya")),
        "{:?}",
        setup.log(id).await
    );
    // It is not the Storyboard Gate: the Storyboard cannot be approved.
    assert!(matches!(
        setup.studio().approve_storyboard(id).await,
        Err(StoryboardGateError::NotAtGate)
    ));
    let storyboard = setup.studio().storyboard(id).await.unwrap().unwrap();
    assert!(!storyboard.at_gate);
}

#[tokio::test]
async fn autopilot_never_bypasses_the_budget_decision_pause() {
    let setup = setup().await;
    let autopilot = ReviewGateSettings {
        idea: GateMode::Autopilot,
        story: GateMode::Autopilot,
        storyboard: GateMode::Autopilot,
        ..ReviewGateSettings::default()
    };
    setup
        .studio()
        .edit_review_gates(setup.niche, autopilot)
        .await
        .unwrap();

    let id = setup.start(Usd::from_cents(10)).await;

    let production = setup.studio().production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Storyboard),
        "{:?}",
        setup.log(id).await
    );
    assert!(production.budget_pause.is_some());
    assert!(
        !setup
            .log(id)
            .await
            .iter()
            .any(|message| message.contains("Storyboard Gate lolos otomatis")),
        "{:?}",
        setup.log(id).await
    );
    assert!(setup.video.requests().is_empty(), "no Motion Clip");
}

#[tokio::test]
async fn raising_the_budget_for_this_production_only_goes_on_and_keeps_the_niche_default() {
    let setup = setup().await;
    let studio = setup.studio();
    let id = setup.start(Usd::from_cents(10)).await;

    // Less than the estimate is refused.
    assert!(matches!(
        studio
            .decide_budget(id, BudgetDecision::RaiseBudget(Usd::from_cents(15)))
            .await,
        Err(BudgetDecisionError::BudgetTooLow { estimate }) if estimate == Cost::from_cents(16)
    ));

    studio
        .decide_budget(id, BudgetDecision::RaiseBudget(Usd::from_cents(50)))
        .await
        .unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        production.status,
        ProductionStatus::Done,
        "{:?}",
        setup.log(id).await
    );
    assert_eq!(production.video_budget, Usd::from_cents(50));
    assert_eq!(production.budget_pause, None);
    let niche = studio.niche(setup.niche).await.unwrap().unwrap();
    assert_eq!(
        niche.settings.video_budget,
        Usd::from_cents(300),
        "the Niche default stays"
    );
    // $0.34 left is not enough for a $1.00 Motion Clip: Animated Stills.
    assert!(setup.video.requests().is_empty());
    assert!(production.spent <= Cost::from_cents(50));
    // Answered: there is no decision left to make.
    assert!(matches!(
        studio.decide_budget(id, BudgetDecision::Cancel).await,
        Err(BudgetDecisionError::NotPaused)
    ));
}

#[tokio::test]
async fn going_back_to_the_story_gate_lets_the_operator_shorten_the_story() {
    let setup = setup().await;
    let studio = setup.studio();
    let id = setup.start(Usd::from_cents(10)).await;

    studio
        .decide_budget(id, BudgetDecision::BackToStoryGate)
        .await
        .unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );
    assert_eq!(production.budget_pause, None);
    let states: Vec<StepState> = production.steps.iter().map(|step| step.state).collect();
    use StepState::{Done, Pending, Waiting};
    assert_eq!(
        states,
        [
            Done, Waiting, Pending, Pending, Pending, Pending, Pending, Pending, Pending, Pending
        ]
    );
    let review = studio.story_review(id).await.unwrap().unwrap();
    assert_eq!(review.state, StoryGateState::Waiting);
    assert!(
        setup
            .log(id)
            .await
            .iter()
            .any(|message| message.contains("Kembali ke Story Gate")),
    );

    // Approved as it is, the Story costs the same: the decision comes again.
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Storyboard);
    assert!(production.budget_pause.is_some());
    assert_eq!(production.spent, Cost::from_cents(16), "stills are reused");
}

#[tokio::test]
async fn cancelling_ends_the_production_where_it_paused() {
    let setup = setup().await;
    let studio = setup.studio();
    let id = setup.start(Usd::from_cents(10)).await;

    studio
        .decide_budget(id, BudgetDecision::Cancel)
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Cancelled, Step::Storyboard)
    );
    assert_eq!(production.budget_pause, None);
    assert_eq!(production.spent, Cost::from_cents(16));
    assert!(setup.video.requests().is_empty());
    assert!(matches!(
        studio
            .decide_budget(id, BudgetDecision::RaiseBudget(Usd::from_cents(50)))
            .await,
        Err(BudgetDecisionError::NotPaused)
    ));
}

#[tokio::test]
async fn a_still_made_again_at_the_storyboard_gate_can_pause_the_visuals_before_any_motion_clip() {
    let setup = setup().await;
    let studio = setup.studio();
    // $0.16 of stills fit exactly; every Motion Clip is Downgraded.
    let id = setup.start(Usd::from_cents(16)).await;
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert!(storyboard.at_gate, "{:?}", setup.log(id).await);
    // Making a still again costs another $0.04.
    studio
        .regenerate_still(id, storyboard.scenes[0].id, None)
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    studio.approve_storyboard(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Visuals)
    );
    let pause = production.budget_pause.expect("a budget decision pause");
    assert_eq!(pause.step, Step::Visuals);
    assert_eq!(pause.estimate, Cost::from_cents(20));
    assert!(setup.video.requests().is_empty());

    studio
        .decide_budget(id, BudgetDecision::RaiseBudget(pause.raise_to))
        .await
        .unwrap();
    common::work_through_gates(studio, id).await;
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
}

#[tokio::test]
async fn deciding_when_no_budget_decision_waits_is_refused() {
    let setup = setup().await;
    let studio = setup.studio();
    // Within budget: it waits at the Storyboard Gate instead.
    let id = setup.start(Usd::from_cents(300)).await;
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().budget_pause,
        None
    );
    assert!(matches!(
        studio.decide_budget(id, BudgetDecision::Cancel).await,
        Err(BudgetDecisionError::NotPaused)
    ));
    assert!(matches!(
        studio
            .decide_budget(ProductionId::from(999_999), BudgetDecision::Cancel)
            .await,
        Err(BudgetDecisionError::ProductionNotFound)
    ));
}
