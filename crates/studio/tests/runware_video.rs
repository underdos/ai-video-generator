//! Seam 1: Runware Motion Clips (spec #64, US 6, 7, 10). New Niches make
//! their Motion Clips with Seedance 1.0 Pro Fast on Runware; existing
//! Niches keep their video model. A Production on the new defaults plans
//! its Video Budget estimate at Runware's list prices and needs no other
//! provider. The video picker offers Seedance and Kling 2.5 Turbo under a
//! Runware group, first, with their estimates per 5 s clip.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{TempDir, short_niche, studio_with, work_through_gates, work_to_storyboard_gate};
use db::testing::TestDb;
use providers::image::ImageRouter;
use providers::keys::{BoxFuture, ProviderEndpoints, StandInKeyValidator};
use providers::media_model::MediaProvider;
use providers::stand_in::{StandInImages, StandInVideo};
use providers::video::{RunwareVideo, VideoGenerator, VideoRequest, VideoRouter};
use providers::{Billed, Cost, Media, ProviderError, Providers};
use studio::{
    AssetStore, Capability, ManualClock, MasterKey, NicheSettings, NicheStyle, ProductionStatus,
    Provider, StartProduction, Studio, VisualKind,
};

const SEEDANCE: &str = "runware:bytedance:2@2";
const KLING_2_5_TURBO: &str = "runware:klingai:6@0";

/// The Runware video adapter as the app wires it, with the clip made by
/// the video stand-in: the real adapter quotes and says how long a clip may
/// be (nothing listens at its endpoint), and each clip is billed to Runware
/// at what the adapter quotes for it.
#[derive(Clone)]
struct RunwareStandIn {
    clips: StandInVideo,
    runware: Arc<RunwareVideo>,
}

impl RunwareStandIn {
    fn new() -> Self {
        let clips = StandInVideo::new();
        clips.set_longest_clip(Duration::from_secs(12));
        Self {
            clips,
            runware: Arc::new(RunwareVideo::new(
                &ProviderEndpoints::all_at("http://127.0.0.1:9"),
                Arc::new(NoKeys),
            )),
        }
    }
}

impl VideoGenerator for RunwareStandIn {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(async move {
            let clip = self.clips.generate(request).await?;
            Ok(Billed::new(
                clip.value,
                Provider::Runware,
                self.runware.quote(&request.model, request.duration),
            ))
        })
    }

    fn quote(&self, model: &str, duration: Duration) -> Cost {
        self.runware.quote(model, duration)
    }

    fn longest_clip(&self, model: &str) -> Duration {
        self.runware.longest_clip(model)
    }
}

struct NoKeys;

impl providers::KeyStore for NoKeys {
    fn api_key(&self, _provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}

/// Seedance 1.0 Pro Fast at 720p: $0.02059 for each second asked for, the
/// Scene's length rounded up to a whole second.
fn seedance_price(duration: Duration) -> Cost {
    let seconds = duration.as_secs_f64().ceil() as i64;
    Cost::from_micros(20_590 * seconds)
}

#[tokio::test]
async fn a_new_niche_makes_its_motion_clips_with_seedance_on_runware() {
    let harness = studio_with(Providers::stand_ins()).await;

    let niche = short_niche(&harness.studio).await;

    let style = harness.studio.niche(niche).await.unwrap().unwrap().style;
    assert_eq!(style.video_model.as_deref(), Some(SEEDANCE));
    assert_eq!(style.video_provider(), Provider::Runware);
    assert_eq!(NicheStyle::default().video_model.as_deref(), Some(SEEDANCE));
}

#[tokio::test]
async fn existing_niches_keep_their_video_model() {
    let (_db, pool) = TestDb::migrated_before("runware default video model").await;
    let assets = TempDir::new();
    let studio = Studio::new(pool.clone())
        .with_clock(ManualClock::starting_now())
        .with_assets(AssetStore::new(assets.path()));
    // One Niche on the earlier default, one on Animated Stills only.
    let on_default = short_niche(&studio).await;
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

    db::migrate(&pool).await.unwrap();

    let video_model = async |id| studio.niche(id).await.unwrap().unwrap().style.video_model;
    assert_eq!(
        video_model(on_default).await.as_deref(),
        Some("fal:fal-ai/bytedance/seedance/v1/pro/fast/image-to-video")
    );
    assert_eq!(video_model(stills_only).await, None);
    let new_niche = studio
        .create_niche(NicheSettings {
            name: "Misteri Laut".into(),
            content_direction: "Kisah misteri dari laut Nusantara.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    assert_eq!(video_model(new_niche).await.as_deref(), Some(SEEDANCE));
}

#[tokio::test]
async fn a_production_on_the_new_defaults_makes_every_motion_clip_with_runware() {
    let fal_video = StandInVideo::new();
    let runware = RunwareStandIn::new();
    let runware_images = StandInImages::new();
    runware_images.script().bill_as(Provider::Runware, None);
    let providers = Providers {
        images: Arc::new(
            ImageRouter::new()
                .with(MediaProvider::Fal, Arc::new(StandInImages::new()))
                .with(MediaProvider::Runware, Arc::new(runware_images)),
        ),
        video: Arc::new(
            VideoRouter::new()
                .with(MediaProvider::Fal, Arc::new(fal_video.clone()))
                .with(MediaProvider::Runware, Arc::new(runware.clone())),
        ),
        ..Providers::stand_ins()
    };
    let harness = studio_with(providers).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Bus hantu jurusan Bekasi yang lewat tengah malam.".into(),
            format: None,
            video_budget: None,
            narrator_voice: None,
            dry_run: false,
        })
        .await
        .unwrap();

    work_to_storyboard_gate(studio, id).await;

    // The Video Budget estimate plans every Scene's clip at Seedance's
    // Runware price for its length.
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert!(!storyboard.scenes.is_empty());
    let mut planned = Cost::ZERO;
    for scene in &storyboard.scenes {
        assert_eq!(scene.visual_kind, VisualKind::MotionClip, "{scene:?}");
        assert!(scene.duration <= Duration::from_secs(12), "one clip each");
        assert!(scene.duration > Duration::from_secs(1), "{scene:?}");
        assert_eq!(
            scene.motion_clip_cost,
            seedance_price(scene.duration),
            "{scene:?}"
        );
        planned += scene.motion_clip_cost;
    }
    assert_eq!(storyboard.estimated_cost, planned + storyboard.music_cost);

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(fal_video.requests().is_empty(), "nothing goes to fal.ai");
    let clips = runware.clips.requests();
    assert_eq!(clips.len(), storyboard.scenes.len(), "one clip a Scene");
    assert!(
        clips.iter().all(|request| request.model == "bytedance:2@2"),
        "the Runware adapter gets the AIR: {:?}",
        clips.iter().map(|r| &r.model).collect::<Vec<_>>()
    );
    let video: Vec<_> = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Video)
        .collect();
    assert_eq!(video.len(), clips.len(), "every clip is charged");
    assert!(
        video
            .iter()
            .all(|entry| entry.charge.provider == Provider::Runware),
        "charged to Runware: {video:?}"
    );
}

#[tokio::test]
async fn the_video_picker_offers_seedance_and_kling_under_runware_first() {
    let (_db, pool) = TestDb::migrated().await;
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new());

    let choices = studio.media_model_choices().await.unwrap();

    let runware = &choices.video[0];
    assert_eq!(runware.provider, MediaProvider::Runware, "Runware first");
    assert_eq!(runware.account, None, "no Runware account saved yet");
    let offered: Vec<(&str, &str, Cost)> = runware
        .models
        .iter()
        .map(|model| (model.id, model.name, model.estimate))
        .collect();
    // Per 5 s clip: Seedance 5 × $0.02059, Kling 5 × $0.042.
    assert_eq!(
        offered,
        vec![
            (
                SEEDANCE,
                "Seedance 1.0 Pro Fast · 720p",
                Cost::from_micros(102_950)
            ),
            (
                KLING_2_5_TURBO,
                "Kling 2.5 Turbo",
                Cost::from_micros(210_000)
            ),
        ]
    );
    assert_eq!(runware.models[0].estimate.to_string(), "$0.10");
    assert_eq!(runware.models[1].estimate.to_string(), "$0.21");

    studio
        .save_api_key(Provider::Runware, "rw-test-0123456789abcdefrW9t")
        .await
        .unwrap();
    let choices = studio.media_model_choices().await.unwrap();
    assert_eq!(choices.video[0].account.as_deref(), Some("Utama"));
}
