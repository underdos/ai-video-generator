//! Seam 1: a finished Production delivers its Final Video with a Publish
//! Kit (US 81, 83–85, 96): title, description, hashtags in the Niche
//! language, thumbnail options to choose from, downloadable files, the
//! AI-label reminder, the cost per step from the spending ledger, and how
//! long its Working Files are kept.

mod common;

use std::sync::Arc;

use common::{short_niche, studio, studio_with};
use providers::stand_in::{
    StandInImages, StandInMusic, StandInSpeech, StandInVideo, StandInWriter,
};
use providers::{Cost, Providers};
use studio::{
    Clock, DEFAULT_WORKING_FILES_RETENTION, Language, NicheSettings, ProductionStatus,
    StartProduction, Step, ThumbnailError,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn manual(niche: studio::NicheId, dry_run: bool) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run,
        narrator_voice: None,
    }
}

/// Real providers (scripted stand-ins) that each report a price per call.
struct Priced {
    writer: StandInWriter,
    speech: StandInSpeech,
    images: StandInImages,
    video: StandInVideo,
    music: StandInMusic,
}

impl Priced {
    fn new() -> Self {
        let priced = Self {
            writer: StandInWriter::new(),
            speech: StandInSpeech::new(),
            images: StandInImages::new(),
            video: StandInVideo::new(),
            music: StandInMusic::new(),
        };
        priced.writer.script().charge(Cost::from_cents(2));
        priced.speech.script().charge(Cost::from_cents(1));
        priced.images.script().charge(Cost::from_cents(3));
        priced.video.script().charge(Cost::from_cents(7));
        priced.music.script().charge(Cost::from_cents(5));
        priced
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            speech: Arc::new(self.speech.clone()),
            azure_speech: Arc::new(providers::stand_in::StandInSpeech::azure()),
            images: Arc::new(self.images.clone()),
            video: Arc::new(self.video.clone()),
            quality: Arc::new(providers::stand_in::StandInQuality::new()),
            music: Arc::new(self.music.clone()),
            sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
            aligner: Arc::new(providers::stand_in::StandInAligner::new()),
            trends: Vec::new(),
        }
    }
}

#[tokio::test]
async fn a_finished_production_delivers_its_final_video_with_a_publish_kit() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche, true)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let delivered = studio.final_video(id).await.unwrap().expect("delivered");

    assert_eq!((delivered.width, delivered.height), (1080, 1920));
    assert_eq!(delivered.fps, 30);
    let seconds = delivered.duration.as_secs_f64();
    assert!((13.5..=16.5).contains(&seconds), "{seconds} s");
    let video = studio
        .production_asset(id, &delivered.video.key)
        .await
        .unwrap()
        .expect("the Final Video can be downloaded");
    assert!(video.to_string_lossy().ends_with(".mp4"));
    assert_eq!(
        delivered.video.bytes,
        std::fs::metadata(&video).unwrap().len()
    );

    let kit = &delivered.publish_kit;
    assert!(!kit.title.is_empty());
    assert!(!kit.description.is_empty());
    assert!(!kit.hashtags.is_empty());
    assert!(kit.hashtags.iter().all(|tag| !tag.starts_with('#')));

    let text_file = studio
        .production_asset(id, &kit.file.key)
        .await
        .unwrap()
        .expect("the Publish Kit can be downloaded");
    let text = std::fs::read_to_string(text_file).unwrap();
    assert!(text.contains(&kit.title), "{text}");
    assert!(text.contains(&kit.description), "{text}");
    for tag in &kit.hashtags {
        assert!(text.contains(&format!("#{tag}")), "{text}");
    }
    // The reminder to tick the platform's AI-generated content label.
    assert!(text.contains("Altered or synthetic content"), "{text}");
    assert!(text.contains("AI-generated"), "{text}");
}

#[tokio::test]
async fn the_publish_kit_is_written_in_the_niche_language() {
    let priced = Priced::new();
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let mut settings = NicheSettings {
        name: "Urban Legends".into(),
        content_direction: "Urban legends from around the world.".into(),
        language: Language::English,
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();

    let id = studio.start_production(manual(niche, false)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let briefs = priced.writer.publish_kit_briefs();
    assert_eq!(briefs.len(), 1, "{briefs:?}");
    assert_eq!(briefs[0].language, "en");
    assert!(studio.final_video(id).await.unwrap().is_some());
}

#[tokio::test]
async fn thumbnail_options_come_from_different_scenes_and_the_operator_picks_one() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche, true)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let delivered = studio.final_video(id).await.unwrap().unwrap();
    let options = delivered.publish_kit.thumbnails.clone();
    assert_eq!(options.len(), 3, "{options:?}");
    let keys: std::collections::HashSet<_> = options.iter().map(|o| o.file.key.clone()).collect();
    assert_eq!(keys.len(), 3);
    for option in &options {
        assert!(option.file.bytes > 0);
        assert!(
            studio
                .production_asset(id, &option.file.key)
                .await
                .unwrap()
                .is_some()
        );
    }
    // The first option is chosen until the Operator picks another.
    let chosen: Vec<bool> = options.iter().map(|o| o.chosen).collect();
    assert_eq!(chosen, [true, false, false]);
    assert_eq!(
        delivered.publish_kit.thumbnail().file.key,
        options[0].file.key
    );

    studio
        .choose_thumbnail(id, &options[2].file.key)
        .await
        .unwrap();

    let delivered = studio.final_video(id).await.unwrap().unwrap();
    let chosen: Vec<bool> = delivered
        .publish_kit
        .thumbnails
        .iter()
        .map(|o| o.chosen)
        .collect();
    assert_eq!(chosen, [false, false, true]);
    assert_eq!(
        delivered.publish_kit.thumbnail().file.key,
        options[2].file.key
    );
}

#[tokio::test]
async fn only_an_offered_thumbnail_can_be_chosen() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche, true)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let refused = studio.choose_thumbnail(id, "final.mp4").await;
    assert!(
        matches!(refused, Err(ThumbnailError::UnknownThumbnail)),
        "{refused:?}"
    );
    let missing = studio
        .choose_thumbnail(
            studio::ProductionId::from(id.get() + 1000),
            "thumbnail-1.png",
        )
        .await;
    assert!(
        matches!(missing, Err(ThumbnailError::ProductionNotFound)),
        "{missing:?}"
    );
}

#[tokio::test]
async fn a_production_still_running_has_no_final_video_yet() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche, true)).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );

    assert!(studio.final_video(id).await.unwrap().is_none());
    let refused = studio.choose_thumbnail(id, "thumbnail-1.png").await;
    assert!(
        matches!(refused, Err(ThumbnailError::NotReady)),
        "{refused:?}"
    );
}

#[tokio::test]
async fn the_cost_breakdown_per_step_comes_from_the_spending_ledger() {
    let priced = Priced::new();
    let harness = studio_with(priced.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche, false)).await.unwrap();
    common::work_through_gates(studio, id).await;

    let delivered = studio.final_video(id).await.unwrap().unwrap();

    let lines = Cost::from_cents(i64::from(priced.speech.script().calls()));
    let stills = Cost::from_cents(3 * i64::from(priced.images.script().calls()));
    let clips = Cost::from_cents(7 * i64::from(priced.video.script().calls()));
    assert!(!clips.is_zero(), "Motion Clips were made");
    let per_step: Vec<(Step, Cost)> = delivered
        .cost
        .per_step
        .iter()
        .map(|entry| (entry.step, entry.cost))
        .collect();
    assert_eq!(
        per_step,
        vec![
            // The Story and its check.
            (Step::Story, Cost::from_cents(4)),
            (Step::Voices, lines),
            (Step::Storyboard, stills),
            (Step::Visuals, clips),
            (Step::Music, Cost::from_cents(5)),
            (Step::PublishKit, Cost::from_cents(2)),
        ]
    );
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(delivered.cost.total, production.spent);
    assert_eq!(
        delivered.cost.total,
        Cost::from_cents(4 + 5 + 2) + lines + stills + clips
    );
}

#[tokio::test]
async fn working_files_are_kept_for_the_retention_period_after_the_final_video() {
    let harness = studio().await;
    let niche = short_niche(&harness.studio).await;
    let made_at = harness.clock.now();
    let id = harness
        .studio
        .start_production(manual(niche, true))
        .await
        .unwrap();
    common::work_through_gates(&harness.studio, id).await;

    let delivered = harness.studio.final_video(id).await.unwrap().unwrap();
    assert_eq!(DEFAULT_WORKING_FILES_RETENTION, time::Duration::days(14));
    assert_eq!(delivered.working_files_retention, time::Duration::days(14));
    assert_eq!(
        delivered.working_files_until,
        made_at + time::Duration::days(14)
    );

    let shorter = harness
        .studio
        .clone()
        .with_working_files_retention(time::Duration::days(3));
    let delivered = shorter.final_video(id).await.unwrap().unwrap();
    assert_eq!(
        delivered.working_files_until,
        made_at + time::Duration::days(3)
    );
}
