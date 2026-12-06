//! Seam 1: the Story Gate (US 42–50). The writer turns the Idea into a
//! Story, and the Production waits for the Operator to approve, edit,
//! revise, or reject it.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::stand_in::{
    STAND_IN_DELIVERY, StandInImages, StandInMusic, StandInSpeech, StandInWriter,
};
use providers::{Cost, Providers};
use studio::{
    FactualClaim, LineEdit, ProductionId, ProductionStatus, SceneEdit, StartProduction, Step,
    StepState, StoryEdit, StoryGateError, StoryGateState,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

/// Real providers (scripted stand-ins), each reporting a price per call.
struct Scripted {
    writer: StandInWriter,
    speech: StandInSpeech,
    images: StandInImages,
    music: StandInMusic,
}

impl Scripted {
    fn new() -> Self {
        let scripted = Self {
            writer: StandInWriter::new(),
            speech: StandInSpeech::new(),
            images: StandInImages::new(),
            music: StandInMusic::new(),
        };
        scripted.writer.script().charge(Cost::from_cents(2));
        scripted.speech.script().charge(Cost::from_cents(1));
        scripted.images.script().charge(Cost::from_cents(3));
        scripted.music.script().charge(Cost::from_cents(5));
        scripted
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

/// A real Production of [`IDEA`], run until it stops at the Story Gate.
async fn at_story_gate(scripted: &Scripted) -> (Harness, ProductionId) {
    let harness = studio_with(scripted.providers()).await;
    let niche = short_niche(&harness.studio).await;
    let id = harness
        .studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    harness.studio.work_until_idle().await.unwrap();
    (harness, id)
}

#[tokio::test]
async fn a_production_waits_at_the_story_gate_with_scenes_of_visual_descriptions_and_narrator_lines()
 {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Story);
    let story_step = production
        .steps
        .iter()
        .find(|progress| progress.step == Step::Story)
        .unwrap();
    assert_eq!(story_step.state, StepState::Waiting);

    let review = studio.story_review(id).await.unwrap().expect("a Story");
    assert!(review.scenes.len() >= 2, "{review:?}");
    for scene in &review.scenes {
        assert!(!scene.visual_description.trim().is_empty(), "{scene:?}");
        assert!(!scene.lines.is_empty(), "{scene:?}");
        assert!(
            scene.lines.iter().all(|line| line.character.is_none()),
            "Slice 1 Stories are narrated: {scene:?}"
        );
    }
    assert_eq!(scripted.speech.script().calls(), 0, "nothing is voiced yet");
}

#[tokio::test]
async fn approving_the_story_voices_every_line_and_runs_on_to_the_final_video() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;

    studio.approve_story(id).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(production.final_video.is_some());
    let review = studio.story_review(id).await.unwrap().unwrap();
    let lines: usize = review.scenes.iter().map(|scene| scene.lines.len()).sum();
    assert_eq!(scripted.speech.script().calls() as usize, lines);
    assert_eq!(review.state, StoryGateState::Approved);
    // Speech reads each Line's text, never its delivery note.
    let texts: Vec<String> = review
        .scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| line.text.clone())
        .collect();
    let spoken: Vec<String> = scripted
        .speech
        .spoken()
        .into_iter()
        .map(|request| request.text)
        .collect();
    assert_eq!(spoken, texts);
    assert!(spoken.iter().all(|text| !text.contains(STAND_IN_DELIVERY)));
}

#[tokio::test]
async fn rejecting_the_story_ends_the_production_without_further_cost() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;
    let spent = studio.production(id).await.unwrap().unwrap().spent;

    studio.reject_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Rejected);
    assert_eq!(production.spent, spent);
    assert_eq!(scripted.speech.script().calls(), 0);
    assert_eq!(scripted.images.script().calls(), 0);
    assert_eq!(
        studio.story_review(id).await.unwrap().unwrap().state,
        StoryGateState::Rejected
    );
    assert!(matches!(
        studio.approve_story(id).await,
        Err(StoryGateError::NotWaiting)
    ));
}

fn as_edit(review: &studio::StoryReview) -> Vec<SceneEdit> {
    review
        .scenes
        .iter()
        .map(|scene| SceneEdit {
            id: scene.id,
            visual_description: scene.visual_description.clone(),
            lines: scene
                .lines
                .iter()
                .map(|line| LineEdit {
                    id: line.id,
                    text: line.text.clone(),
                    delivery: line.delivery.clone().unwrap_or_default(),
                })
                .collect(),
        })
        .collect()
}

#[tokio::test]
async fn inline_edits_of_lines_scene_descriptions_and_scene_order_persist() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;
    let before = studio.story_review(id).await.unwrap().unwrap();

    // Move the last Scene first, and rewrite its description and first Line.
    let mut scenes = as_edit(&before);
    let mut last = scenes.pop().unwrap();
    last.visual_description = "Layar HP menyala di jok kosong.".into();
    last.lines[0].text = "Notifikasi itu masuk lagi.".into();
    scenes.insert(0, last.clone());
    studio.edit_story(id, StoryEdit { scenes }).await.unwrap();

    let after = studio.story_review(id).await.unwrap().unwrap();
    assert_eq!(after.scenes[0].id, last.id);
    assert_eq!(
        after.scenes[0].visual_description,
        "Layar HP menyala di jok kosong."
    );
    assert_eq!(after.scenes[0].lines[0].text, "Notifikasi itu masuk lagi.");
    assert_eq!(after.scenes[1].id, before.scenes[0].id);
    assert_eq!(after.scenes.len(), before.scenes.len());
    assert_eq!(after.state, StoryGateState::Waiting);
    assert!(after.checks.content.unwrap().edited_after);

    // The edited Story is the one that gets voiced.
    studio.approve_story(id).await.unwrap();
    common::work_through_gates(studio, id).await;
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
}

#[tokio::test]
async fn each_line_shows_its_delivery_note_and_an_edited_note_keeps_the_lines_voice() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;
    let before = studio.story_review(id).await.unwrap().unwrap();
    assert!(
        before
            .scenes
            .iter()
            .flat_map(|scene| &scene.lines)
            .all(|line| line.delivery.as_deref() == Some(STAND_IN_DELIVERY)),
        "the writer's notes are shown: {before:?}"
    );
    // A Line that already has a voice (no command voices one before the
    // gate is passed, so it is set up directly).
    let voiced = before.scenes[0].lines[0].id;
    sqlx::query(
        "UPDATE lines SET voice_asset = 'scene-1/line-1.mp3', duration_ms = 4321, \
         start_ms = 0 WHERE id = $1",
    )
    .bind(voiced.get())
    .execute(&harness.pool)
    .await
    .unwrap();

    let mut scenes = as_edit(&before);
    scenes[0].lines[0].delivery = "  Berbisik,   tekan kata terakhir. ".into();
    scenes[1].lines[0].delivery = " ".into();
    studio.edit_story(id, StoryEdit { scenes }).await.unwrap();

    let after = studio.story_review(id).await.unwrap().unwrap();
    let first = &after.scenes[0].lines[0];
    assert_eq!(
        first.delivery.as_deref(),
        Some("Berbisik, tekan kata terakhir.")
    );
    assert_eq!(first.text, before.scenes[0].lines[0].text);
    assert_eq!(first.duration_ms, 4321, "the Line keeps its voice");
    assert_eq!(
        after.scenes[1].lines[0].delivery, None,
        "an emptied note is gone"
    );
    assert_eq!(after.scenes[2].lines, before.scenes[2].lines);
    assert_eq!(
        scripted.speech.script().calls(),
        0,
        "nothing is voiced again"
    );
}

#[tokio::test]
async fn an_edit_that_does_not_match_the_story_or_empties_a_line_is_refused() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;
    let review = studio.story_review(id).await.unwrap().unwrap();

    let mut missing_scene = as_edit(&review);
    missing_scene.remove(0);
    assert!(matches!(
        studio
            .edit_story(
                id,
                StoryEdit {
                    scenes: missing_scene
                }
            )
            .await,
        Err(StoryGateError::StoryChanged)
    ));
    let mut empty_line = as_edit(&review);
    empty_line[0].lines[0].text = "  ".into();
    assert!(matches!(
        studio
            .edit_story(id, StoryEdit { scenes: empty_line })
            .await,
        Err(StoryGateError::EmptyLine(_))
    ));
    assert_eq!(studio.story_review(id).await.unwrap().unwrap(), review);
}

#[tokio::test]
async fn a_revision_with_feedback_is_shown_in_progress_and_then_replaces_the_story() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;
    let before = studio.story_review(id).await.unwrap().unwrap();
    let writer_calls = scripted.writer.script().calls();

    studio
        .request_story_revision(id, "Hook-nya kurang nendang")
        .await
        .unwrap();

    let revising = studio.story_review(id).await.unwrap().unwrap();
    assert_eq!(
        revising.state,
        StoryGateState::Revising {
            revision: 1,
            feedback: "Hook-nya kurang nendang".into()
        }
    );
    assert!(matches!(
        studio.approve_story(id).await,
        Err(StoryGateError::NotWaiting)
    ));

    studio.work_until_idle().await.unwrap();

    let revised = studio.story_review(id).await.unwrap().unwrap();
    assert_eq!(revised.state, StoryGateState::Waiting);
    assert_eq!(revised.revisions, 1);
    assert_ne!(revised.title, before.title);
    assert!(
        revised.scenes[0]
            .visual_description
            .contains("Hook-nya kurang nendang"),
        "{revised:?}"
    );
    assert!(
        revised.checks.content.is_some(),
        "the revised Story is checked"
    );
    assert!(
        revised
            .scenes
            .iter()
            .flat_map(|scene| &scene.lines)
            .all(|line| line.delivery.is_some()),
        "the revised Lines have delivery notes: {revised:?}"
    );
    // The revision and its check are paid for; nothing else is.
    assert_eq!(scripted.writer.script().calls(), writer_calls + 2);
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.spent, before.spent + Cost::from_cents(4));
}

#[tokio::test]
async fn a_cancelled_revision_keeps_the_story_waiting_at_the_gate() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;
    let before = studio.story_review(id).await.unwrap().unwrap();

    studio
        .request_story_revision(id, "Lebih seram")
        .await
        .unwrap();
    studio.cancel_story_revision(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let after = studio.story_review(id).await.unwrap().unwrap();
    assert_eq!(after.state, StoryGateState::Waiting);
    assert_eq!(after.scenes, before.scenes);
    assert_eq!(after.title, before.title);
    assert!(matches!(
        studio.cancel_story_revision(id).await,
        Err(StoryGateError::NotRevising)
    ));
    assert!(matches!(
        studio.request_story_revision(id, "   ").await,
        Err(StoryGateError::FeedbackMissing)
    ));
}

#[tokio::test]
async fn the_automatic_checks_cover_word_budget_story_template_content_rules_and_factual_claims() {
    let scripted = Scripted::new();
    scripted.writer.claim(vec![FactualClaim {
        claim: "Jembatan Ancol dibangun tahun 1970.".into(),
        supported: false,
    }]);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let mut settings = studio.niche(niche).await.unwrap().unwrap().settings;
    settings.avoid_list = vec!["ojol".into()];
    studio.edit_niche(niche, settings).await.unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();

    let checks = studio.story_review(id).await.unwrap().unwrap().checks;
    // 15 s of Indonesian at 2.5 words per second.
    assert_eq!(checks.word_budget.budget, 38);
    assert!(checks.word_budget.passed(), "{checks:?}");
    let beats: Vec<(&str, bool)> = checks
        .story_template
        .beats
        .iter()
        .map(|beat| (beat.name.as_str(), beat.present))
        .collect();
    assert_eq!(
        beats,
        vec![
            ("Hook", true),
            ("Build", true),
            ("Payoff", true),
            ("CTA", true)
        ]
    );
    assert!(checks.story_template.passed());
    let content = checks.content.expect("the Story was checked");
    assert_eq!(content.rule_violations.len(), 1, "{content:?}");
    assert!(content.rule_violations[0].contains("ojol"));
    assert_eq!(
        content.factual_claims,
        vec![FactualClaim {
            claim: "Jembatan Ancol dibangun tahun 1970.".into(),
            supported: false,
        }]
    );
    assert!(!content.edited_after);
}

#[tokio::test]
async fn a_dry_run_waits_at_the_story_gate_too() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();

    let review = studio.story_review(id).await.unwrap().unwrap();
    assert_eq!(review.state, StoryGateState::Waiting);
    assert!(review.dry_run);
    assert_eq!(review.spent, Cost::ZERO);
    assert_eq!(scripted.writer.script().calls(), 0);
}

#[tokio::test]
async fn answers_need_a_production_waiting_at_the_story_gate() {
    let scripted = Scripted::new();
    let (harness, id) = at_story_gate(&scripted).await;
    let studio = &harness.studio;

    assert!(matches!(
        studio.approve_story(ProductionId::from(9999)).await,
        Err(StoryGateError::NotFound)
    ));
    studio.approve_story(id).await.unwrap();
    assert!(matches!(
        studio.approve_story(id).await,
        Err(StoryGateError::NotWaiting)
    ));
    assert!(matches!(
        studio.reject_story(id).await,
        Err(StoryGateError::NotWaiting)
    ));
    assert!(matches!(
        studio.request_story_revision(id, "lagi").await,
        Err(StoryGateError::NotWaiting)
    ));
}
