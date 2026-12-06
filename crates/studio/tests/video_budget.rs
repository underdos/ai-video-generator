//! Seam 1: Motion Clips, the Video Budget estimate, and Downgrade (spec #1,
//! US 60, 62, 65, 66, 70, 72). Before any Motion Clip is made the
//! Production's cost is estimated; over the Video Budget, the least
//! important Scenes are Downgraded to Animated Stills. The Operator sees
//! the plan and the estimate at the Storyboard Gate and can switch a
//! Scene's visual kind. Motion Clips are made from the Scene's still, as
//! many as the Scene's voiced length needs, and the Final Video uses them.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Harness, short_niche, studio_with};
use compositor::Compositor;
use providers::stand_in::{
    StandInImages, StandInMusic, StandInSpeech, StandInVideo, StandInWriter,
};
use providers::{Cost, ProviderError, Providers};
use studio::{
    Capability, GateMode, NicheId, ProductionId, ProductionStatus, ReviewGateSettings,
    StartProduction, StoryboardGateError, Usd, VisualKind,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

/// Real providers (scripted stand-ins): a still costs 4 cents, a Motion
/// Clip what the test sets.
struct Setup {
    video: StandInVideo,
    harness: Harness,
    niche: NicheId,
}

async fn setup(clip: Cost) -> Setup {
    setup_with_music(clip, Cost::ZERO).await
}

/// Like [`setup`], with generated Background Music costing `music`.
async fn setup_with_music(clip: Cost, music_cost: Cost) -> Setup {
    let music = StandInMusic::new();
    music.script().charge(music_cost);
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let video = StandInVideo::new();
    video.script().charge(clip);
    let harness = studio_with(Providers {
        writer: Arc::new(StandInWriter::new()),
        speech: Arc::new(StandInSpeech::new()),
        azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
        images: Arc::new(images),
        video: Arc::new(video.clone()),
        quality: Arc::new(providers::stand_in::StandInQuality::new()),
        music: Arc::new(music),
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
    /// Starts a real Production with `budget` and runs it until it waits
    /// at the Storyboard Gate.
    async fn at_gate(&self, budget: Option<Usd>) -> ProductionId {
        let studio = &self.harness.studio;
        let id = studio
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
        common::work_to_storyboard_gate(studio, id).await;
        id
    }

    fn studio(&self) -> &studio::Studio {
        &self.harness.studio
    }

    async fn kinds(&self, id: ProductionId) -> Vec<VisualKind> {
        let storyboard = self.studio().storyboard(id).await.unwrap().unwrap();
        storyboard
            .scenes
            .iter()
            .map(|scene| scene.visual_kind)
            .collect()
    }

    async fn charges(&self, id: ProductionId, capability: Capability) -> Vec<Cost> {
        self.studio()
            .production_spending(id)
            .await
            .unwrap()
            .into_iter()
            .filter(|entry| entry.charge.capability == capability)
            .map(|entry| entry.charge.cost)
            .collect()
    }
}

use VisualKind::{AnimatedStill as Still, MotionClip as Motion};

#[tokio::test]
async fn within_the_video_budget_every_scene_is_planned_as_a_motion_clip() {
    let setup = setup(Cost::from_cents(10)).await;
    let id = setup.at_gate(None).await;

    let storyboard = setup.studio().storyboard(id).await.unwrap().unwrap();

    // The stand-in writer plays the four beats of the default Story
    // Template in a 15 s Story: Hook, Build, Payoff, CTA.
    assert_eq!(storyboard.scenes.len(), 4, "{storyboard:?}");
    assert_eq!(setup.kinds(id).await, [Motion, Motion, Motion, Motion]);
    assert!(storyboard.scenes.iter().all(|scene| !scene.downgraded));
    assert!(
        storyboard
            .scenes
            .iter()
            .all(|scene| scene.motion_clip_cost == Cost::from_cents(10))
    );
    assert_eq!(storyboard.downgrade, None);
    assert_eq!(storyboard.estimated_cost, Cost::from_cents(40));
    assert_eq!(storyboard.spent, Cost::from_cents(16), "four stills");
    assert_eq!(storyboard.video_budget, Usd::from_cents(300));
    assert!(storyboard.motion_clips_available);
    assert!(
        setup.video.requests().is_empty(),
        "no Motion Clip before the Storyboard is approved"
    );
}

#[tokio::test]
async fn over_the_video_budget_the_least_important_scenes_are_downgraded_with_a_notice() {
    let setup = setup(Cost::from_cents(100)).await;

    // $0.16 of stills + 4 × $1.00 of Motion Clips is over $2.50.
    let id = setup.at_gate(Some(Usd::from_cents(250))).await;

    let storyboard = setup.studio().storyboard(id).await.unwrap().unwrap();
    // The optional CTA goes first, then the Build; the Hook and the Payoff
    // carry the Story and stay Motion Clips.
    assert_eq!(setup.kinds(id).await, [Motion, Still, Motion, Still]);
    let downgraded: Vec<bool> = storyboard.scenes.iter().map(|s| s.downgraded).collect();
    assert_eq!(downgraded, [false, true, false, true]);
    let notice = storyboard.downgrade.expect("a Downgrade notice");
    assert_eq!(notice.first_estimate, Cost::from_cents(416));
    assert_eq!(notice.scenes, [2, 4]);
    assert_eq!(storyboard.estimated_cost, Cost::from_cents(200));
    assert!(storyboard.spent + storyboard.estimated_cost <= Cost::from_cents(250));
    let activity = setup.studio().production_activity(id).await.unwrap();
    assert!(
        activity
            .iter()
            .any(|event| event.message.contains("di-Downgrade")),
        "{activity:?}"
    );
}

#[tokio::test]
async fn the_estimate_includes_the_background_music_still_to_generate() {
    let setup = setup_with_music(Cost::from_cents(10), Cost::from_cents(100)).await;

    // $0.16 of stills + $1.00 of music + 4 × $0.10 of Motion Clips is over
    // $1.50; without the music it would fit.
    let id = setup.at_gate(Some(Usd::from_cents(150))).await;

    let storyboard = setup.studio().storyboard(id).await.unwrap().unwrap();
    assert_eq!(setup.kinds(id).await, [Motion, Motion, Motion, Still]);
    let notice = storyboard.downgrade.expect("a Downgrade notice");
    assert_eq!(notice.first_estimate, Cost::from_cents(156));
    assert_eq!(storyboard.music_cost, Cost::from_cents(100));
    assert_eq!(storyboard.estimated_cost, Cost::from_cents(130));
}

#[tokio::test]
async fn library_only_music_adds_nothing_to_the_estimate() {
    let setup = setup_with_music(Cost::from_cents(10), Cost::from_cents(100)).await;
    let studio = setup.studio();
    let library = common::TempDir::new();
    std::fs::write(library.path().join("hening.wav"), b"RIFF").unwrap();
    let mut style = studio.niche(setup.niche).await.unwrap().unwrap().style;
    style.music_folder = Some(library.path().to_owned());
    studio.edit_niche_style(setup.niche, style).await.unwrap();
    studio
        .edit_music_settings(
            setup.niche,
            studio::MusicSettings {
                source: studio::MusicMode::Library,
                ..studio::MusicSettings::default()
            },
        )
        .await
        .unwrap();

    let id = setup.at_gate(Some(Usd::from_cents(150))).await;

    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(storyboard.downgrade, None);
    assert_eq!(storyboard.music_cost, Cost::ZERO);
    assert_eq!(storyboard.estimated_cost, Cost::from_cents(40));
}

#[tokio::test]
async fn the_operator_switches_a_scene_between_motion_clip_and_animated_still() {
    let setup = setup(Cost::from_cents(100)).await;
    let id = setup.at_gate(Some(Usd::from_cents(250))).await;
    let studio = setup.studio();
    let scenes = studio.storyboard(id).await.unwrap().unwrap().scenes;

    studio
        .switch_visual_kind(id, scenes[1].id, Motion)
        .await
        .unwrap();
    studio
        .switch_visual_kind(id, scenes[0].id, Still)
        .await
        .unwrap();

    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(setup.kinds(id).await, [Still, Motion, Motion, Still]);
    assert!(!storyboard.scenes[0].downgraded, "chosen, not Downgraded");
    assert!(!storyboard.scenes[1].downgraded);
    assert_eq!(storyboard.estimated_cost, Cost::from_cents(200));

    let stranger = studio
        .storyboard(setup.at_gate(None).await)
        .await
        .unwrap()
        .unwrap()
        .scenes[0]
        .id;
    assert!(matches!(
        studio.switch_visual_kind(id, stranger, Still).await,
        Err(StoryboardGateError::SceneNotFound)
    ));
    studio.approve_storyboard(id).await.unwrap();
    assert!(matches!(
        studio.switch_visual_kind(id, scenes[3].id, Motion).await,
        Err(StoryboardGateError::NotAtGate)
    ));
}

#[tokio::test]
async fn approving_makes_each_motion_clip_from_its_still_and_the_final_video_plays_them() {
    let setup = setup(Cost::from_cents(10)).await;
    // Scenes of about 3.75 s take two clips of at most 2 s each.
    setup.video.set_longest_clip(Duration::from_secs(2));
    let id = setup.at_gate(None).await;
    let studio = setup.studio();
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    let pieces: usize = storyboard
        .scenes
        .iter()
        .map(|scene| scene.duration.as_millis().div_ceil(2000) as usize)
        .sum();
    assert_eq!(
        storyboard.estimated_cost,
        Cost::from_cents(10 * pieces as i64)
    );

    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let requests = setup.video.requests();
    assert_eq!(requests.len(), pieces);
    assert!(
        requests
            .iter()
            .all(|request| request.image.extension == "png")
    );
    assert!(
        requests
            .iter()
            .all(|request| request.duration <= Duration::from_secs(2))
    );
    assert!(
        requests
            .iter()
            .all(|request| (request.width, request.height) == (1080, 1920))
    );
    let clips = setup.charges(id, Capability::Video).await;
    assert_eq!(clips, vec![Cost::from_cents(10); pieces]);

    let video = studio
        .production_asset(id, "final.mp4")
        .await
        .unwrap()
        .expect("a Final Video");
    let probe = Compositor::default().probe(&video).await.unwrap();
    assert_eq!((probe.width, probe.height), (1080, 1920));
    assert!((probe.fps - 30.0).abs() < 0.01, "fps {}", probe.fps);
    assert!(
        probe.duration.abs_diff(storyboard.voiced) < Duration::from_millis(200),
        "{:?} vs voiced {:?}",
        probe.duration,
        storyboard.voiced
    );
    assert!(probe.has_audio);
}

#[tokio::test]
async fn the_estimate_runs_again_before_any_motion_clip_and_keeps_the_operators_choices() {
    let setup = setup(Cost::from_cents(100)).await;
    let id = setup.at_gate(Some(Usd::from_cents(250))).await;
    let studio = setup.studio();
    let scenes = studio.storyboard(id).await.unwrap().unwrap().scenes;
    // The Operator wants the Build and the CTA moving instead: four Motion
    // Clips no longer fit.
    for scene in [&scenes[1], &scenes[3]] {
        studio
            .switch_visual_kind(id, scene.id, Motion)
            .await
            .unwrap();
    }

    common::work_through_gates(studio, id).await;

    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
    assert_eq!(setup.kinds(id).await, [Still, Motion, Still, Motion]);
    assert_eq!(setup.video.requests().len(), 2);
    let spent = studio.production(id).await.unwrap().unwrap().spent;
    assert!(spent <= Cost::from_cents(250), "spent {spent}");
}

/// The Storyboard Gate on Autopilot, the Video Budget `budget`: where the
/// Production stops, and its activity log.
async fn on_autopilot(setup: &Setup, budget: Usd) -> (ProductionId, Vec<String>) {
    let studio = setup.studio();
    let autopilot = ReviewGateSettings {
        storyboard: GateMode::Autopilot,
        ..ReviewGateSettings::default()
    };
    studio
        .edit_review_gates(setup.niche, autopilot)
        .await
        .unwrap();
    let id = setup.at_gate(Some(budget)).await;
    let log = studio
        .production_activity(id)
        .await
        .unwrap()
        .into_iter()
        .map(|event| event.message)
        .collect();
    (id, log)
}

#[tokio::test]
async fn after_a_downgrade_the_storyboard_gate_on_autopilot_passes_and_logs_it() {
    let setup = setup(Cost::from_cents(100)).await;

    let (id, log) = on_autopilot(&setup, Usd::from_cents(250)).await;

    let production = setup.studio().production(id).await.unwrap().unwrap();
    assert_eq!(
        production.status,
        ProductionStatus::Done,
        "a budget overrun fixes itself on Autopilot: {log:?}"
    );
    assert!(
        log.iter().any(
            |message| message.starts_with("Storyboard Gate lolos otomatis (Autopilot)")
                && message.contains("2 Scene di-Downgrade")
        ),
        "{log:?}"
    );
    assert_eq!(setup.kinds(id).await, [Motion, Still, Motion, Still]);
    assert!(
        production.spent <= Cost::from_cents(250),
        "spent {}",
        production.spent
    );
}

#[tokio::test]
async fn within_the_video_budget_the_storyboard_gate_on_autopilot_passes() {
    let setup = setup(Cost::from_cents(10)).await;

    let (id, log) = on_autopilot(&setup, Usd::from_cents(300)).await;

    let production = setup.studio().production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{log:?}");
    assert!(
        log.iter()
            .any(|message| message.contains("Storyboard Gate lolos otomatis")),
        "{log:?}"
    );
}

#[tokio::test]
async fn a_niche_without_a_video_model_makes_animated_stills_only() {
    let setup = setup(Cost::from_cents(10)).await;
    let studio = setup.studio();
    let mut style = studio.niche(setup.niche).await.unwrap().unwrap().style;
    style.video_model = None;
    studio.edit_niche_style(setup.niche, style).await.unwrap();
    let id = setup.at_gate(None).await;

    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(setup.kinds(id).await, [Still, Still, Still, Still]);
    assert!(!storyboard.motion_clips_available);
    assert_eq!(storyboard.downgrade, None);
    assert_eq!(storyboard.estimated_cost, Cost::ZERO);
    assert!(matches!(
        studio
            .switch_visual_kind(id, storyboard.scenes[0].id, Motion)
            .await,
        Err(StoryboardGateError::NoVideoModel)
    ));

    common::work_through_gates(studio, id).await;
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
    assert!(setup.video.requests().is_empty());
}

#[tokio::test]
async fn a_motion_clip_that_fails_retryably_is_made_again_without_paying_twice() {
    let setup = setup(Cost::from_cents(10)).await;
    setup.video.set_longest_clip(Duration::from_secs(2));
    // The first clip is made; the second fails once, retryably.
    setup.video.script().pass_next(1);
    setup
        .video
        .script()
        .fail_next(1, ProviderError::retryable("fal.ai: 503"));
    let id = setup.at_gate(None).await;
    let studio = setup.studio();

    common::work_through_gates(studio, id).await;
    setup.harness.clock.advance(time::Duration::minutes(5));
    common::work_through_gates(studio, id).await;

    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
    let made = setup.video.requests().len() - 1;
    assert_eq!(setup.charges(id, Capability::Video).await.len(), made);
}
