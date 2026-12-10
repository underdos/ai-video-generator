//! Seam 1: provider-qualified image and video models, the cheaper fal.ai
//! defaults, and the model picker grouped by provider (spec #54, US 16–22).
//! A Niche stores `fal:<endpoint>`; the routing generators hand the
//! endpoint to the fal.ai adapter.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{short_niche, studio_with, work_through_gates, work_to_storyboard_gate};
use db::testing::TestDb;
use providers::image::ImageRouter;
use providers::keys::{ProviderEndpoints, StandInKeyValidator};
use providers::media_model::MediaProvider;
use providers::stand_in::{
    StandInAligner, StandInImages, StandInMusic, StandInQuality, StandInSoundEffects,
    StandInSpeech, StandInVideo, StandInWriter,
};
use providers::video::{FalVideo, VideoRouter};
use providers::{Cost, Providers};
use studio::{
    AssetStore, ManualClock, MasterKey, NicheSettings, NicheStyle, ProductionStatus, Provider,
    StartProduction, Studio,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";
const FLUX_2_DEV: &str = "fal:fal-ai/flux-2";
const SEEDANCE: &str = "fal:fal-ai/bytedance/seedance/v1/pro/fast/image-to-video";

/// Real providers: stand-ins behind the routing generators, as the app
/// wires the fal.ai adapters (and Runware's, for new Niches' stills).
fn routed(images: &StandInImages, video: &StandInVideo) -> Providers {
    Providers {
        writer: Arc::new(StandInWriter::new()),
        speech: Arc::new(StandInSpeech::new()),
        azure_speech: Arc::new(StandInSpeech::azure()),
        images: Arc::new(
            ImageRouter::new()
                .with(MediaProvider::Fal, Arc::new(images.clone()))
                .with(MediaProvider::Runware, Arc::new(images.clone())),
        ),
        video: Arc::new(VideoRouter::new().with(MediaProvider::Fal, Arc::new(video.clone()))),
        quality: Arc::new(StandInQuality::new()),
        music: Arc::new(StandInMusic::new()),
        sound_effects: Arc::new(StandInSoundEffects::new()),
        aligner: Arc::new(StandInAligner::new()),
        trends: Vec::new(),
    }
}

fn start(niche: studio::NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        narrator_voice: None,
        dry_run: false,
    }
}

#[tokio::test]
async fn a_bare_fal_endpoint_is_saved_qualified() {
    let harness = studio_with(Providers::stand_ins()).await;
    let niche = short_niche(&harness.studio).await;

    harness
        .studio
        .edit_niche_style(
            niche,
            NicheStyle {
                image_model: "fal-ai/flux/schnell".into(),
                video_model: Some("fal-ai/kling-video/v2.1/pro/image-to-video".into()),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();

    let style = harness.studio.niche(niche).await.unwrap().unwrap().style;
    assert_eq!(style.image_model, "fal:fal-ai/flux/schnell");
    assert_eq!(
        style.video_model.as_deref(),
        Some("fal:fal-ai/kling-video/v2.1/pro/image-to-video")
    );
}

#[tokio::test]
async fn the_model_id_migration_qualifies_existing_niches_and_their_productions_still_make_a_final_video()
 {
    let (_db, pool) = TestDb::migrated_before("provider qualified media models").await;
    let assets = common::TempDir::new();
    let images = StandInImages::new();
    let video = StandInVideo::new();
    let studio = Studio::new(pool.clone())
        .with_clock(ManualClock::starting_now())
        .with_assets(AssetStore::new(assets.path()))
        .with_providers(routed(&images, &video));
    // Niches as the earlier schema stored them: bare fal.ai endpoints, the
    // old defaults, and one without Motion Clips.
    let niche = short_niche(&studio).await;
    let stills_only = studio
        .create_niche(NicheSettings {
            name: "Sejarah Singkat".into(),
            content_direction: "Sejarah Nusantara dalam satu menit.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    sqlx::query("UPDATE niches SET video_model = NULL WHERE id = $1")
        .bind(stills_only.get())
        .execute(&pool)
        .await
        .unwrap();
    // A Production the earlier schema was making (written with plain SQL).
    let steps = [
        "idea",
        "story",
        "recording",
        "voices",
        "storyboard",
        "visuals",
        "music",
        "assembly",
        "publish_kit",
    ];
    let production = common::insert_old_production(&pool, niche, &steps, false).await;
    common::start_old_production(&pool, production).await;
    let production = studio::ProductionId::from(production);

    db::migrate(&pool).await.unwrap();

    let style = studio.niche(niche).await.unwrap().unwrap().style;
    assert_eq!(style.image_model, "fal:fal-ai/flux-pro/v1.1");
    assert_eq!(
        style.video_model.as_deref(),
        Some("fal:fal-ai/kling-video/v2.1/standard/image-to-video"),
        "an existing Niche keeps the models it chose"
    );
    let stills_only = studio.niche(stills_only).await.unwrap().unwrap().style;
    assert_eq!(stills_only.video_model, None, "no Motion Clips stays none");

    work_through_gates(&studio, production).await;

    let finished = studio.production(production).await.unwrap().unwrap();
    assert_eq!(finished.status, ProductionStatus::Done, "{finished:?}");
    let still_models: Vec<String> = images.requests().into_iter().map(|r| r.model).collect();
    assert!(!still_models.is_empty());
    assert!(
        still_models
            .iter()
            .all(|model| model == "fal-ai/flux-pro/v1.1"),
        "the fal.ai adapter gets the bare endpoint: {still_models:?}"
    );
    let clip_models: Vec<String> = video.requests().into_iter().map(|r| r.model).collect();
    assert!(!clip_models.is_empty());
    assert!(
        clip_models
            .iter()
            .all(|model| model == "fal-ai/kling-video/v2.1/standard/image-to-video"),
        "{clip_models:?}"
    );
}

#[tokio::test]
async fn the_video_budget_estimate_prices_seedance_clips_from_fals_price_table() {
    let images = StandInImages::new();
    let mut providers = routed(&images, &StandInVideo::new());
    // The real fal.ai video adapter quotes; nothing listens at its
    // endpoint, and nothing is generated before the Storyboard Gate.
    let fal = FalVideo::new(
        &ProviderEndpoints::all_at("http://127.0.0.1:9"),
        Arc::new(NoKeys),
    );
    providers.video = Arc::new(VideoRouter::new().with(MediaProvider::Fal, Arc::new(fal)));
    let harness = studio_with(providers).await;
    let niche = short_niche(&harness.studio).await;
    // New Niches default to Seedance on Runware (`runware_video.rs`).
    harness
        .studio
        .edit_niche_style(
            niche,
            NicheStyle {
                video_model: Some(SEEDANCE.into()),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    let id = harness.studio.start_production(start(niche)).await.unwrap();

    work_to_storyboard_gate(&harness.studio, id).await;

    let storyboard = harness.studio.storyboard(id).await.unwrap().unwrap();
    assert!(!storyboard.scenes.is_empty());
    let mut planned = Cost::ZERO;
    for scene in &storyboard.scenes {
        // Seedance 1.0 Pro Fast at 720p: 720 × 1280 × 24 fps / 1024 video
        // tokens a second at $1 per million = $0.0216 a second, asked for
        // in whole seconds from 2 s.
        let seconds = scene.duration.as_secs_f64().ceil().max(2.0) as i64;
        assert!(scene.duration <= Duration::from_secs(12), "one clip each");
        assert_eq!(
            scene.motion_clip_cost,
            Cost::from_micros(21_600 * seconds),
            "{scene:?}"
        );
        planned += scene.motion_clip_cost;
    }
    assert_eq!(storyboard.estimated_cost, planned + storyboard.music_cost);
}

#[tokio::test]
async fn the_model_picker_groups_models_by_provider_with_their_estimates() {
    let (_db, pool) = TestDb::migrated().await;
    let validator = StandInKeyValidator::new();
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(validator);

    let choices = studio.media_model_choices().await.unwrap();

    let fal_group = |groups: &[studio::ModelGroup]| {
        groups
            .iter()
            .find(|group| group.provider == MediaProvider::Fal)
            .expect("a fal.ai group")
            .clone()
    };
    let fal = &fal_group(&choices.images);
    assert_eq!(fal.account, None, "no fal.ai account saved yet");
    let estimate = |id: &str| {
        fal.models
            .iter()
            .find(|model| model.id == id)
            .unwrap_or_else(|| panic!("{id} offered"))
            .estimate
    };
    // Per video: 10 stills, 3 of them with Characters (Seedream 4.5 Edit,
    // $0.04). FLUX.2 Dev: 7 × $0.024 + 3 × $0.04.
    assert_eq!(estimate(FLUX_2_DEV), Cost::from_micros(288_000));
    // FLUX 1.1 Pro: 7 × $0.08 + 3 × $0.04.
    assert_eq!(estimate("fal:fal-ai/flux-pro/v1.1"), Cost::from_cents(68));
    assert_eq!(
        fal.models[0].id, FLUX_2_DEV,
        "fal.ai's cheapest good model first"
    );

    let fal_video = &fal_group(&choices.video);
    let clip = |id: &str| {
        fal_video
            .models
            .iter()
            .find(|model| model.id == id)
            .unwrap_or_else(|| panic!("{id} offered"))
            .estimate
    };
    // Per 5 s clip.
    assert_eq!(clip(SEEDANCE), Cost::from_micros(108_000));
    assert_eq!(
        clip("fal:fal-ai/kling-video/v2.1/standard/image-to-video"),
        Cost::from_cents(28)
    );
    assert_eq!(
        clip("fal:fal-ai/kling-video/v2.1/pro/image-to-video"),
        Cost::from_cents(49)
    );

    studio
        .save_api_key(Provider::Fal, "fal-key-0123456789abcdef")
        .await
        .unwrap();
    let choices = studio.media_model_choices().await.unwrap();
    // Each group names the provider's active account.
    assert_eq!(fal_group(&choices.images).account.as_deref(), Some("Utama"));
    assert_eq!(fal_group(&choices.video).account.as_deref(), Some("Utama"));
}

struct NoKeys;

impl providers::KeyStore for NoKeys {
    fn api_key(
        &self,
        _provider: Provider,
    ) -> providers::keys::BoxFuture<'_, Result<Option<String>, providers::ProviderError>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}
