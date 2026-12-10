//! Seam 1: Autopilot per Review Gate (US 16, 20, 34, 41). Each Review Gate
//! of a Niche is Manual or Autopilot; on Autopilot the gate approves itself
//! (the top-scored Idea, a Story that passes the Content Rules, the
//! Storyboard) and the Production moves on. The same *Review Gate* tab holds
//! the Idea Backlog expiry and the Novelty threshold.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::Providers;
use providers::stand_in::StandInWriter;
use providers::writer::FactualClaim;
use studio::{
    GateMode, IdeaGateState, NicheId, NicheProblem, ProductionId, ProductionStatus,
    ReviewGateSettings, SaveNicheError, StartProduction, StartResearch, Step, Studio,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn settings(idea: GateMode, story: GateMode, storyboard: GateMode) -> ReviewGateSettings {
    ReviewGateSettings {
        idea,
        story,
        storyboard,
        ..ReviewGateSettings::default()
    }
}

fn research(niche: NicheId) -> StartResearch {
    StartResearch {
        niche,
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

fn own_idea(niche: NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

async fn activity(studio: &Studio, id: ProductionId) -> Vec<String> {
    studio
        .production_activity(id)
        .await
        .unwrap()
        .into_iter()
        .map(|entry| entry.message)
        .collect()
}

async fn harness_with(writer: &StandInWriter) -> Harness {
    studio_with(Providers {
        writer: Arc::new(writer.clone()),
        ..Providers::stand_ins()
    })
    .await
}

#[tokio::test]
async fn a_new_niche_has_every_review_gate_on_manual_and_a_seven_day_idea_backlog() {
    let harness = common::studio().await;
    let niche = short_niche(&harness.studio).await;

    let gates = harness
        .studio
        .niche(niche)
        .await
        .unwrap()
        .unwrap()
        .review_gates;

    assert_eq!(gates.idea, GateMode::Manual);
    assert_eq!(gates.story, GateMode::Manual);
    assert_eq!(gates.storyboard, GateMode::Manual);
    assert_eq!(gates.idea_backlog_days, 7);
    assert_eq!(gates.novelty_threshold, 40);
}

#[tokio::test]
async fn review_gate_settings_are_kept_per_niche() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let other = short_niche(studio).await;
    let chosen = ReviewGateSettings {
        idea: GateMode::Autopilot,
        story: GateMode::Autopilot,
        storyboard: GateMode::Manual,
        coded_scenes: GateMode::Autopilot,
        idea_backlog_days: 3,
        novelty_threshold: 65,
    };

    studio
        .edit_review_gates(niche, chosen.clone())
        .await
        .unwrap();

    assert_eq!(
        studio.niche(niche).await.unwrap().unwrap().review_gates,
        chosen
    );
    assert_eq!(
        studio.niche(other).await.unwrap().unwrap().review_gates,
        ReviewGateSettings::default()
    );
}

#[tokio::test]
async fn review_gate_settings_out_of_range_are_refused() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let wrong = ReviewGateSettings {
        idea_backlog_days: 0,
        novelty_threshold: 101,
        ..ReviewGateSettings::default()
    };

    let result = studio.edit_review_gates(niche, wrong).await;

    match result {
        Err(SaveNicheError::Invalid(problems)) => assert_eq!(
            problems,
            [
                NicheProblem::IdeaBacklogDaysOutOfRange {
                    min_days: 1,
                    max_days: 30
                },
                NicheProblem::NoveltyThresholdOutOfRange,
            ]
        ),
        other => panic!("expected Invalid, got {other:?}"),
    }
    assert!(matches!(
        studio
            .edit_review_gates(NicheId::from(999_999), ReviewGateSettings::default())
            .await,
        Err(SaveNicheError::NotFound)
    ));
}

#[tokio::test]
async fn with_every_gate_on_autopilot_a_researched_production_reaches_its_final_video_alone() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let autopilot = settings(
        GateMode::Autopilot,
        GateMode::Autopilot,
        GateMode::Autopilot,
    );
    studio.edit_review_gates(niche, autopilot).await.unwrap();

    let id = studio.start_research(research(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done);
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Chosen);
    let top = gate.ideas.iter().max_by_key(|idea| idea.score).unwrap();
    assert!(top.chosen, "the top-scored Idea is chosen");
    assert_eq!(gate.ideas.iter().filter(|idea| idea.chosen).count(), 1);
    let log = activity(studio, id).await;
    for gate in ["Idea Gate", "Story Gate", "Storyboard Gate"] {
        assert!(
            log.iter()
                .any(|message| message.contains(gate) && message.contains("Autopilot")),
            "the activity log records the {gate} auto-approval: {log:?}"
        );
    }
    assert!(
        log.iter()
            .any(|message| message.contains(&top.title) && message.contains("Autopilot")),
        "the auto-approval names the chosen Idea: {log:?}"
    );
    assert!(
        !log.iter()
            .any(|message| message.starts_with("Menunggu review"))
    );
}

#[tokio::test]
async fn a_manual_gate_still_waits_when_the_gates_before_it_are_on_autopilot() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let ideas_and_stories = settings(GateMode::Autopilot, GateMode::Autopilot, GateMode::Manual);
    studio
        .edit_review_gates(niche, ideas_and_stories)
        .await
        .unwrap();

    let id = studio.start_research(research(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Storyboard);
}

#[tokio::test]
async fn on_manual_the_idea_gate_waits_even_when_later_gates_are_on_autopilot() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let later = settings(GateMode::Manual, GateMode::Autopilot, GateMode::Autopilot);
    studio.edit_review_gates(niche, later).await.unwrap();

    let id = studio.start_research(research(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Idea);
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    studio.choose_idea(id, gate.ideas[0].id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
}

#[tokio::test]
async fn story_gate_autopilot_waits_for_the_operator_when_the_story_breaks_a_content_rule() {
    let writer = StandInWriter::new();
    let harness = harness_with(&writer).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let mut niche_settings = studio.niche(niche).await.unwrap().unwrap().settings;
    niche_settings.avoid_list = vec!["ojol".into()];
    studio.edit_niche(niche, niche_settings).await.unwrap();
    let autopilot = settings(
        GateMode::Autopilot,
        GateMode::Autopilot,
        GateMode::Autopilot,
    );
    studio.edit_review_gates(niche, autopilot).await.unwrap();

    let id = studio.start_production(own_idea(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Story);
    let log = activity(studio, id).await;
    assert!(
        log.iter()
            .any(|message| message.contains("Content Rules") && message.contains("Autopilot")),
        "the activity log says why Autopilot did not pass the Story: {log:?}"
    );
}

#[tokio::test]
async fn story_gate_autopilot_waits_when_a_factual_claim_is_not_backed_by_evidence() {
    let writer = StandInWriter::new();
    writer.claim(vec![FactualClaim {
        claim: "Jembatan Ancol dibangun tahun 1970.".into(),
        supported: false,
    }]);
    let harness = harness_with(&writer).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let autopilot = settings(GateMode::Manual, GateMode::Autopilot, GateMode::Autopilot);
    studio.edit_review_gates(niche, autopilot).await.unwrap();

    let id = studio.start_production(own_idea(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Story);
}

#[tokio::test]
async fn story_gate_autopilot_passes_a_story_whose_claims_are_backed() {
    let writer = StandInWriter::new();
    writer.claim(vec![FactualClaim {
        claim: "Jembatan Ancol ramai dibahas minggu ini.".into(),
        supported: true,
    }]);
    let harness = harness_with(&writer).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let story_only = settings(GateMode::Manual, GateMode::Autopilot, GateMode::Manual);
    studio.edit_review_gates(niche, story_only).await.unwrap();

    let id = studio.start_production(own_idea(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Storyboard);
}

#[tokio::test]
async fn the_operator_can_approve_a_story_that_autopilot_held_back() {
    let writer = StandInWriter::new();
    let harness = harness_with(&writer).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let mut niche_settings = studio.niche(niche).await.unwrap().unwrap().settings;
    niche_settings.avoid_list = vec!["ojol".into()];
    studio.edit_niche(niche, niche_settings).await.unwrap();
    let story_only = settings(GateMode::Manual, GateMode::Autopilot, GateMode::Autopilot);
    studio.edit_review_gates(niche, story_only).await.unwrap();
    let id = studio.start_production(own_idea(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
}
