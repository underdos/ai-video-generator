//! Seam 1: the Storyboard Gate (spec #1, US 58, 59, 61, 63, 64). One still
//! per Scene in the Niche's visual style, each Scene's voiced audio next to
//! it, regenerating a single still with feedback, and approving.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Harness, short_niche, studio_with};
use compositor::Compositor;
use providers::stand_in::{StandInImages, StandInMusic, StandInSpeech, StandInWriter};
use providers::{Cost, ProviderError, Providers};
use studio::{
    Capability, NicheId, ProductionId, ProductionStatus, StartProduction, Step, StepState,
    StoryboardGateError, VisualKind, VisualStyle,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

/// Real providers (scripted stand-ins); a still costs 4 cents.
struct Setup {
    images: StandInImages,
    harness: Harness,
    niche: NicheId,
}

async fn setup() -> Setup {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let harness = studio_with(Providers {
        writer: Arc::new(StandInWriter::new()),
        speech: Arc::new(StandInSpeech::new()),
        azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
        images: Arc::new(images.clone()),
        video: Arc::new(providers::stand_in::StandInVideo::new()),
        quality: Arc::new(providers::stand_in::StandInQuality::new()),
        music: Arc::new(StandInMusic::new()),
        sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
        aligner: Arc::new(providers::stand_in::StandInAligner::new()),
        trends: Vec::new(),
    })
    .await;
    let niche = short_niche(&harness.studio).await;
    Setup {
        images,
        harness,
        niche,
    }
}

impl Setup {
    /// Starts a real Production and runs it until it waits at the
    /// Storyboard Gate.
    async fn at_gate(&self) -> ProductionId {
        let studio = &self.harness.studio;
        let id = studio
            .start_production(StartProduction {
                niche: self.niche,
                idea: IDEA.into(),
                format: None,
                video_budget: None,
                dry_run: false,
                narrator_voice: None,
            })
            .await
            .unwrap();
        common::work_to_storyboard_gate(studio, id).await;
        id
    }
}

#[tokio::test]
async fn a_production_waits_at_the_storyboard_gate_with_one_still_per_scene() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let mut style = studio.niche(setup.niche).await.unwrap().unwrap().style;
    style.visual_style = VisualStyle::Watercolor;
    style.image_model = "fal:fal-ai/flux/schnell".into();
    studio.edit_niche_style(setup.niche, style).await.unwrap();

    let id = setup.at_gate().await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Storyboard);
    let storyboard_step = production
        .steps
        .iter()
        .find(|progress| progress.step == Step::Storyboard)
        .unwrap();
    assert_eq!(storyboard_step.state, StepState::Waiting);

    let storyboard = studio.storyboard(id).await.unwrap().expect("a Storyboard");
    assert!(storyboard.at_gate);
    assert!(storyboard.scenes.len() >= 2, "{storyboard:?}");
    let requests = setup.images.requests();
    assert_eq!(requests.len(), storyboard.scenes.len());
    for request in &requests {
        assert_eq!(request.style, VisualStyle::Watercolor.prompt());
        assert_eq!(request.model, "fal:fal-ai/flux/schnell");
        assert_eq!((request.width, request.height), (1080, 1920));
    }
    for (scene, number) in storyboard.scenes.iter().zip(1..) {
        assert_eq!(scene.number, number);
        // Motion Clips are free here, so every Scene is planned as one.
        assert_eq!(scene.visual_kind, VisualKind::MotionClip);
        assert!(!scene.visual_description.is_empty());
        assert!(!scene.regenerating);
        let still = studio
            .production_asset(id, scene.still.as_deref().expect("a still"))
            .await
            .unwrap()
            .expect("the still is stored");
        assert!(still.is_file());
    }
    let stills = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Image)
        .count();
    assert_eq!(stills, storyboard.scenes.len());
}

#[tokio::test]
async fn each_scene_carries_its_voiced_audio_and_the_gate_sums_it_up() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let id = setup.at_gate().await;

    let storyboard = studio.storyboard(id).await.unwrap().unwrap();

    let compositor = Compositor::default();
    let mut total = Duration::ZERO;
    for scene in &storyboard.scenes {
        let audio = studio
            .production_asset(id, scene.audio.as_deref().expect("Scene audio"))
            .await
            .unwrap()
            .expect("the audio is stored");
        let length = compositor.duration(&audio).await.unwrap();
        let gap = length.abs_diff(scene.duration);
        assert!(
            gap < Duration::from_millis(100),
            "audio {length:?} vs Scene {:?}",
            scene.duration
        );
        total += scene.duration;
    }
    assert_eq!(storyboard.voiced, total);
    // 15 s target, 2.5 words per second: the voiced total is near 15 s.
    assert!(
        storyboard.voiced.abs_diff(Duration::from_secs(15)) < Duration::from_secs(3),
        "{:?}",
        storyboard.voiced
    );
    let voice_track = studio
        .production_asset(id, storyboard.voice_track.as_deref().expect("voice track"))
        .await
        .unwrap()
        .expect("the voice track is stored");
    let length = compositor.duration(&voice_track).await.unwrap();
    assert!(length.abs_diff(total) < Duration::from_millis(100));

    // The stand-in video model makes Motion Clips for nothing; one more
    // still would cost what the image model charges.
    assert_eq!(storyboard.estimated_cost, Cost::ZERO);
    assert_eq!(storyboard.still_price, Cost::from_cents(4));
    assert_eq!(
        storyboard.spent,
        studio.production(id).await.unwrap().unwrap().spent
    );
}

#[tokio::test]
async fn regenerating_one_scene_with_feedback_replaces_only_its_still() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let id = setup.at_gate().await;
    let before = studio.storyboard(id).await.unwrap().unwrap();
    let target = before.scenes[1].clone();

    studio
        .regenerate_still(
            id,
            target.id,
            Some("Spionnya lebih dekat, ada siluet kerudung putih samar.".into()),
        )
        .await
        .unwrap();

    let regenerating = studio.storyboard(id).await.unwrap().unwrap();
    assert!(regenerating.scenes[1].regenerating);
    assert!(
        regenerating
            .scenes
            .iter()
            .filter(|s| s.regenerating)
            .count()
            == 1
    );

    studio.work_until_idle().await.unwrap();

    let after = studio.storyboard(id).await.unwrap().unwrap();
    assert!(after.at_gate);
    assert!(!after.scenes[1].regenerating);
    assert_ne!(after.scenes[1].still, target.still);
    let still = studio
        .production_asset(id, after.scenes[1].still.as_deref().unwrap())
        .await
        .unwrap()
        .expect("the new still is stored");
    assert!(still.is_file());
    for (old, new) in before
        .scenes
        .iter()
        .zip(&after.scenes)
        .filter(|(s, _)| s.id != target.id)
    {
        assert_eq!(
            old.still, new.still,
            "Scene {} was not asked for",
            old.number
        );
    }
    let last = setup.images.requests().pop().unwrap();
    assert!(last.prompt.contains(&target.visual_description));
    assert!(
        last.prompt.contains("siluet kerudung putih"),
        "{}",
        last.prompt
    );
    let stills = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Image)
        .count();
    assert_eq!(stills, before.scenes.len() + 1);
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
}

#[tokio::test]
async fn a_failed_regeneration_keeps_the_old_still_and_says_why() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let id = setup.at_gate().await;
    let before = studio.storyboard(id).await.unwrap().unwrap();
    let target = before.scenes[0].clone();
    setup.images.script().fail_next(
        1,
        ProviderError::fatal("fal.ai: the safety checker blocked the image"),
    );

    studio.regenerate_still(id, target.id, None).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let after = studio.storyboard(id).await.unwrap().unwrap();
    assert!(!after.scenes[0].regenerating);
    assert_eq!(after.scenes[0].still, target.still);
    assert_eq!(
        after.scenes[0].regenerate_error.as_deref(),
        Some("fal.ai: the safety checker blocked the image")
    );
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
}

#[tokio::test]
async fn approving_the_storyboard_continues_to_the_final_video() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let id = setup.at_gate().await;

    studio.approve_storyboard(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(production.final_video.is_some());
    assert!(
        production
            .steps
            .iter()
            .all(|step| step.state == StepState::Done)
    );
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert!(!storyboard.at_gate);
    let activity = studio.production_activity(id).await.unwrap();
    assert!(
        activity
            .iter()
            .any(|entry| entry.message == "Storyboard disetujui"),
        "{activity:?}"
    );
}

#[tokio::test]
async fn the_gate_refuses_answers_it_cannot_take() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let id = setup.at_gate().await;
    let scene = studio.storyboard(id).await.unwrap().unwrap().scenes[0].id;

    // Not while a still is being made again.
    studio.regenerate_still(id, scene, None).await.unwrap();
    assert!(matches!(
        studio.approve_storyboard(id).await,
        Err(StoryboardGateError::Regenerating)
    ));
    assert!(matches!(
        studio.regenerate_still(id, scene, None).await,
        Err(StoryboardGateError::Regenerating)
    ));
    studio.work_until_idle().await.unwrap();

    // Not for a Scene of another Production, or a Production that is not there.
    let other = setup.at_gate().await;
    let foreign = studio.storyboard(other).await.unwrap().unwrap().scenes[0].id;
    assert!(matches!(
        studio.regenerate_still(id, foreign, None).await,
        Err(StoryboardGateError::SceneNotFound)
    ));
    assert!(matches!(
        studio.approve_storyboard(ProductionId::from(424_242)).await,
        Err(StoryboardGateError::ProductionNotFound)
    ));

    // Not once the gate is passed.
    studio.approve_storyboard(id).await.unwrap();
    assert!(matches!(
        studio.approve_storyboard(id).await,
        Err(StoryboardGateError::NotAtGate)
    ));
    assert!(matches!(
        studio.regenerate_still(id, scene, None).await,
        Err(StoryboardGateError::NotAtGate)
    ));
}

#[tokio::test]
async fn a_dry_run_also_waits_at_the_storyboard_gate() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let id = studio
        .start_production(StartProduction {
            niche: setup.niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    common::work_to_storyboard_gate(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Storyboard);
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(storyboard.still_price, Cost::ZERO);
    assert!(setup.images.requests().is_empty());
}

#[tokio::test]
async fn only_recorded_files_of_a_production_are_served() {
    let setup = setup().await;
    let studio = &setup.harness.studio;
    let id = setup.at_gate().await;

    for key in ["../../etc/passwd", "scene-1/nothing.png", ""] {
        assert_eq!(studio.production_asset(id, key).await.unwrap(), None);
    }
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    let still = storyboard.scenes[0].still.clone().unwrap();
    assert_eq!(
        studio
            .production_asset(ProductionId::from(424_242), &still)
            .await
            .unwrap(),
        None
    );
}
