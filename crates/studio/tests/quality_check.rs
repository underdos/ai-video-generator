//! Seam 1: the Quality Check (spec #1, US 73–75). Each generated Scene
//! visual is judged against its description and for visible defects. A
//! failing Motion Clip is made again up to the Niche's limit, then
//! Downgraded to an Animated Still; when that Animated Still fails too, the
//! Production pauses for the Operator. A Niche can turn the check off.
//! The stand-in Quality Check is scripted to find defects.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::quality::QualitySubject;
use providers::stand_in::{
    StandInImages, StandInMusic, StandInQuality, StandInSpeech, StandInVideo, StandInWriter,
};
use providers::{Cost, Providers};
use studio::{
    Capability, GateMode, NicheId, NicheStyle, ProductionId, ProductionStatus,
    QualityCheckSettings, QualityDecision, QualityDecisionError, QualityStatus, ReopenChanges,
    ReviewGateSettings, SceneChange, StartProduction, Step, Usd, VisualKind,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

/// Real providers (scripted stand-ins): a still costs 4 cents, a Motion
/// Clip what the test sets, a Quality Check 1 cent.
struct Setup {
    images: StandInImages,
    video: StandInVideo,
    quality: StandInQuality,
    harness: Harness,
    niche: NicheId,
}

async fn setup(clip: Cost, quality_check: QualityCheckSettings) -> Setup {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let video = StandInVideo::new();
    video.script().charge(clip);
    let quality = StandInQuality::new();
    quality.script().charge(Cost::from_cents(1));
    let harness = studio_with(Providers {
        writer: Arc::new(StandInWriter::new()),
        speech: Arc::new(StandInSpeech::new()),
        azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
        images: Arc::new(images.clone()),
        video: Arc::new(video.clone()),
        quality: Arc::new(quality.clone()),
        music: Arc::new(StandInMusic::new()),
        sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
        aligner: Arc::new(providers::stand_in::StandInAligner::new()),
        trends: Vec::new(),
    })
    .await;
    let niche = short_niche(&harness.studio).await;
    harness
        .studio
        .edit_niche_style(
            niche,
            NicheStyle {
                quality_check,
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    Setup {
        images,
        video,
        quality,
        harness,
        niche,
    }
}

fn attempts(max_attempts: u8) -> QualityCheckSettings {
    QualityCheckSettings {
        enabled: true,
        max_attempts,
    }
}

impl Setup {
    fn studio(&self) -> &studio::Studio {
        &self.harness.studio
    }

    /// Starts a real Production with `budget` and runs it as far as it
    /// goes, approving every Review Gate.
    async fn produce(&self, budget: Option<Usd>) -> ProductionId {
        let id = self
            .studio()
            .start_production(StartProduction {
                niche: self.niche,
                idea: IDEA.into(),
                format: None,
                video_budget: budget,
                dry_run: false,
                narrator_voice: None,
            })
            .await
            .unwrap();
        common::work_through_gates(self.studio(), id).await;
        id
    }

    async fn status(&self, id: ProductionId) -> (ProductionStatus, Step) {
        let production = self.studio().production(id).await.unwrap().unwrap();
        (production.status, production.step)
    }

    async fn quality_charges(&self, id: ProductionId) -> Vec<Cost> {
        self.studio()
            .production_spending(id)
            .await
            .unwrap()
            .into_iter()
            .filter(|entry| entry.charge.capability == Capability::Quality)
            .map(|entry| entry.charge.cost)
            .collect()
    }

    async fn statuses(&self, id: ProductionId) -> Vec<QualityStatus> {
        let report = self.studio().quality_check(id).await.unwrap().unwrap();
        report.scenes.iter().map(|scene| scene.status).collect()
    }
}

#[tokio::test]
async fn every_scene_visual_is_quality_checked_and_passes() {
    let setup = setup(Cost::from_cents(10), attempts(3)).await;

    let id = setup.produce(None).await;

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    let report = setup.studio().quality_check(id).await.unwrap().unwrap();
    assert_eq!(report.max_attempts, 3);
    assert_eq!(report.pause, None);
    // The stand-in writer plays four Scenes in a 15 s Story, each a Motion
    // Clip within the default Video Budget.
    assert_eq!(report.scenes.len(), 4, "{report:?}");
    for scene in &report.scenes {
        assert_eq!(scene.status, QualityStatus::Passed, "{scene:?}");
        assert_eq!(scene.visual_kind, VisualKind::MotionClip);
        assert!(scene.reasons.is_empty());
        assert!(scene.note.is_some(), "the verdict's summary is kept");
    }
    let requests = setup.quality.requests();
    assert_eq!(requests.len(), 4);
    assert!(requests.iter().all(|request| {
        request.subject == QualitySubject::MotionClip
            && !request.frames.is_empty()
            && !request.visual_description.is_empty()
    }));
    assert_eq!(
        setup.quality_charges(id).await,
        vec![Cost::from_cents(1); 4]
    );
}

#[tokio::test]
async fn a_motion_clip_that_fails_its_quality_check_is_made_again_until_it_passes() {
    let setup = setup(Cost::from_cents(10), attempts(3)).await;
    // The Hook's Motion Clip is judged first.
    setup.quality.find_defects_next(1, &["tangan cacat"]);

    let id = setup.produce(None).await;

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    let report = setup.studio().quality_check(id).await.unwrap().unwrap();
    let hook = &report.scenes[0];
    assert_eq!(hook.status, QualityStatus::Passed);
    assert_eq!(hook.visual_kind, VisualKind::MotionClip);
    assert_eq!(hook.reasons, vec!["tangan cacat".to_owned()]);
    assert_eq!(setup.video.requests().len(), 5, "the Hook's clip twice");
    assert_eq!(setup.quality_charges(id).await.len(), 5);
    let spent = setup.studio().production(id).await.unwrap().unwrap().spent;
    // 4 stills, 5 Motion Clips, 5 Quality Checks.
    assert_eq!(spent, Cost::from_cents(16 + 50 + 5));
}

#[tokio::test]
async fn a_motion_clip_that_keeps_failing_is_downgraded_to_an_animated_still_after_the_niches_limit()
 {
    let setup = setup(Cost::from_cents(10), attempts(2)).await;
    setup
        .quality
        .find_defects_next(2, &["teks spion terbalik", "wajah meleleh"]);

    let id = setup.produce(None).await;

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    let report = setup.studio().quality_check(id).await.unwrap().unwrap();
    let hook = &report.scenes[0];
    assert_eq!(hook.status, QualityStatus::Downgraded { attempts: 2 });
    assert_eq!(hook.visual_kind, VisualKind::AnimatedStill);
    assert_eq!(
        hook.reasons,
        vec!["teks spion terbalik, wajah meleleh".to_owned(); 2]
    );
    assert!(
        report.scenes[1..]
            .iter()
            .all(|scene| scene.status == QualityStatus::Passed)
    );
    // Two Motion Clip attempts for the Hook, one for each other Scene.
    assert_eq!(setup.video.requests().len(), 5);
    // The Hook: two Motion Clips, then its still.
    let subjects: Vec<QualitySubject> = setup
        .quality
        .requests()
        .iter()
        .take(3)
        .map(|request| request.subject.clone())
        .collect();
    assert_eq!(
        subjects,
        [
            QualitySubject::MotionClip,
            QualitySubject::MotionClip,
            QualitySubject::Still
        ]
    );
    let storyboard = setup.studio().storyboard(id).await.unwrap().unwrap();
    assert!(
        storyboard.scenes[0].downgraded,
        "a Downgrade, as the Spending page counts"
    );
    assert!(
        setup.studio().final_video(id).await.unwrap().is_some(),
        "the Final Video is made with the Animated Still"
    );
}

#[tokio::test]
async fn a_retry_the_video_budget_cannot_pay_for_downgrades_the_scene_at_once() {
    let setup = setup(Cost::from_cents(50), attempts(3)).await;
    setup.quality.find_defects_next(1, &["tangan cacat"]);

    // $0.16 of stills + 4 × $0.50 of Motion Clips fits $2.50; one more
    // $0.50 clip does not.
    let id = setup.produce(Some(Usd::from_cents(250))).await;

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    let report = setup.studio().quality_check(id).await.unwrap().unwrap();
    assert_eq!(
        report.scenes[0].status,
        QualityStatus::Downgraded { attempts: 1 }
    );
    assert_eq!(
        setup.video.requests().len(),
        4,
        "no retry over the Video Budget"
    );
}

#[tokio::test]
async fn an_animated_still_that_fails_too_pauses_the_production_until_the_operator_accepts_it() {
    let setup = setup(Cost::from_cents(10), attempts(1)).await;
    // The Hook's Motion Clip, then its Animated Still.
    setup.quality.find_defects_next(2, &["wajah meleleh"]);

    let id = setup.produce(None).await;

    assert_eq!(
        setup.status(id).await,
        (ProductionStatus::Waiting, Step::Visuals)
    );
    let report = setup.studio().quality_check(id).await.unwrap().unwrap();
    let pause = report.pause.expect("paused for the Operator");
    assert_eq!(pause.scene, 1);
    assert_eq!(pause.reasons, vec!["wajah meleleh".to_owned(); 2]);
    assert_eq!(
        setup.statuses(id).await,
        [
            QualityStatus::Failed,
            QualityStatus::Waiting,
            QualityStatus::Waiting,
            QualityStatus::Waiting
        ]
    );
    let production = setup.studio().production(id).await.unwrap().unwrap();
    assert_eq!(production.budget_pause, None, "not a budget decision");

    setup
        .studio()
        .decide_quality_check(id, QualityDecision::Accept)
        .await
        .unwrap();
    common::work_through_gates(setup.studio(), id).await;

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    assert_eq!(
        setup.statuses(id).await,
        [
            QualityStatus::Accepted,
            QualityStatus::Passed,
            QualityStatus::Passed,
            QualityStatus::Passed
        ]
    );
    // Nothing the Hook paid for is checked or paid for again.
    assert_eq!(setup.quality_charges(id).await.len(), 2 + 3);
}

#[tokio::test]
async fn autopilot_never_passes_a_failed_animated_still() {
    let setup = setup(Cost::from_cents(10), attempts(1)).await;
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
    setup.quality.find_defects_next(2, &["wajah meleleh"]);

    let id = setup
        .studio()
        .start_production(StartProduction {
            niche: setup.niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    setup.studio().work_until_idle().await.unwrap();

    assert_eq!(
        setup.status(id).await,
        (ProductionStatus::Waiting, Step::Visuals)
    );
    let report = setup.studio().quality_check(id).await.unwrap().unwrap();
    assert_eq!(report.pause.map(|pause| pause.scene), Some(1));
}

#[tokio::test]
async fn at_the_pause_the_operator_can_have_the_still_made_again_and_checked() {
    let setup = setup(Cost::from_cents(10), attempts(1)).await;
    setup.quality.find_defects_next(2, &["teks terbalik"]);
    let id = setup.produce(None).await;
    assert_eq!(setup.status(id).await.0, ProductionStatus::Waiting);
    let stills = setup.images.requests().len();

    setup
        .studio()
        .decide_quality_check(id, QualityDecision::RegenerateStill)
        .await
        .unwrap();
    common::work_through_gates(setup.studio(), id).await;

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    let requests = setup.images.requests();
    assert_eq!(requests.len(), stills + 1, "the Hook's still, once more");
    assert!(
        requests.last().unwrap().prompt.contains("teks terbalik"),
        "the new still avoids what failed: {:?}",
        requests.last()
    );
    let report = setup.studio().quality_check(id).await.unwrap().unwrap();
    assert_eq!(
        report.scenes[0].status,
        QualityStatus::Downgraded { attempts: 1 }
    );
    assert_eq!(report.pause, None);
}

#[tokio::test]
async fn at_the_pause_the_operator_can_cancel_the_production() {
    let setup = setup(Cost::from_cents(10), attempts(1)).await;
    setup.quality.find_defects_next(2, &["teks terbalik"]);
    let id = setup.produce(None).await;

    setup
        .studio()
        .decide_quality_check(id, QualityDecision::Cancel)
        .await
        .unwrap();

    assert_eq!(setup.status(id).await.0, ProductionStatus::Cancelled);
    let again = setup
        .studio()
        .decide_quality_check(id, QualityDecision::Accept)
        .await;
    assert!(
        matches!(again, Err(QualityDecisionError::NotPaused)),
        "{again:?}"
    );
}

#[tokio::test]
async fn with_the_quality_check_off_no_scene_visual_is_checked() {
    let setup = setup(
        Cost::from_cents(10),
        QualityCheckSettings {
            enabled: false,
            max_attempts: 3,
        },
    )
    .await;
    setup.quality.find_defects_next(10, &["tangan cacat"]);

    let id = setup.produce(None).await;

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    assert!(setup.quality.requests().is_empty());
    assert!(setup.quality_charges(id).await.is_empty());
    assert_eq!(setup.studio().quality_check(id).await.unwrap(), None);
}

#[tokio::test]
async fn a_reopen_quality_checks_the_scene_it_makes_again_and_keeps_the_other_verdicts() {
    let setup = setup(Cost::from_cents(10), attempts(3)).await;
    let id = setup.produce(None).await;
    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    let before = setup.studio().quality_check(id).await.unwrap().unwrap();
    let options = setup.studio().reopen_options(id).await.unwrap().unwrap();
    let scene = options.scenes[1].clone();
    let videos = setup.video.requests().len();
    let checks = setup.quality.requests().len();

    // The remade Scene 2's first new Motion Clip fails; the next passes.
    setup.quality.find_defects_next(1, &["wajah meleleh"]);
    setup
        .studio()
        .reopen_production(
            id,
            ReopenChanges {
                scenes: vec![SceneChange {
                    scene: scene.id,
                    feedback: "Lebih gelap.".into(),
                }],
                ..ReopenChanges::default()
            },
        )
        .await
        .unwrap();
    setup.harness.clock.advance(time::Duration::minutes(5));
    setup.studio().work_until_idle().await.unwrap();

    assert_eq!(setup.status(id).await.0, ProductionStatus::Done);
    assert_eq!(
        setup.quality.requests().len(),
        checks + 2,
        "only Scene 2 is checked, twice"
    );
    assert_eq!(
        setup.video.requests().len(),
        videos + 2 * scene.clips as usize,
        "Scene 2's clips are made again after the failed check"
    );
    let after = setup.studio().quality_check(id).await.unwrap().unwrap();
    for (old, new) in before.scenes.iter().zip(&after.scenes) {
        if new.number == 2 {
            assert_eq!(new.status, QualityStatus::Passed, "{new:?}");
            assert_eq!(new.visual_kind, VisualKind::MotionClip);
            assert_eq!(new.reasons, vec!["wajah meleleh".to_owned()]);
        } else {
            assert_eq!(new, old, "the other verdicts are kept");
        }
    }
}
