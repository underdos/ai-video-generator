//! Seam 1: Google Gemini Motion Clips (spec #54, US 12–15). A Niche on
//! Nano Banana 2 + Omni Flash makes its stills and Motion Clips with
//! Google, needs no fal.ai account, plans its Video Budget estimate at Omni
//! Flash's list prices, and goes through the same Storyboard Gate and
//! Compositor as a fal.ai Niche. The video picker offers both resolutions
//! under the Google Gemini group.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{short_niche, studio_with, work_through_gates, work_to_storyboard_gate};
use db::testing::TestDb;
use providers::image::ImageRouter;
use providers::keys::{BoxFuture, ProviderEndpoints, StandInKeyValidator};
use providers::media_model::MediaProvider;
use providers::stand_in::{StandInImages, StandInVideo};
use providers::video::{GoogleVideo, VideoGenerator, VideoRequest, VideoRouter};
use providers::{Billed, Cost, Media, ProviderError, Providers};
use studio::{
    Capability, MasterKey, NicheStyle, ProductionStatus, Provider, StartProduction, Studio,
    VisualKind,
};

const NANO_BANANA_2: &str = "google:gemini-3.1-flash-image@1K";
const OMNI_360P: &str = "google:gemini-omni-1.2-flash@360p";
const OMNI_720P: &str = "google:gemini-omni-1.2-flash@720p";

/// Omni Flash as the app wires it, with the clip made by the video
/// stand-in: the real Google adapter quotes and says how long a clip may
/// be (nothing listens at its endpoint), and each clip is billed to Google
/// at what the adapter quotes for it.
#[derive(Clone)]
struct OmniStandIn {
    clips: StandInVideo,
    google: Arc<GoogleVideo>,
}

impl OmniStandIn {
    fn new() -> Self {
        let clips = StandInVideo::new();
        clips.set_longest_clip(Duration::from_secs(15));
        Self {
            clips,
            google: Arc::new(GoogleVideo::new(
                &ProviderEndpoints::all_at("http://127.0.0.1:9"),
                Arc::new(NoKeys),
            )),
        }
    }
}

impl VideoGenerator for OmniStandIn {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(async move {
            let clip = self.clips.generate(request).await?;
            Ok(Billed::new(
                clip.value,
                Provider::Google,
                self.google.quote(&request.model, request.duration),
            ))
        })
    }

    fn quote(&self, model: &str, duration: Duration) -> Cost {
        self.google.quote(model, duration)
    }

    fn longest_clip(&self, model: &str) -> Duration {
        self.google.longest_clip(model)
    }
}

struct NoKeys;

impl providers::KeyStore for NoKeys {
    fn api_key(&self, _provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        Box::pin(std::future::ready(Ok(None)))
    }
}

/// Real providers with the routers as the app wires them: stand-ins
/// behind `fal:`, Google stand-ins behind `google:`.
struct Routed {
    fal_images: StandInImages,
    fal_video: StandInVideo,
    google_images: StandInImages,
    omni: OmniStandIn,
}

impl Routed {
    fn new() -> Self {
        let google_images = StandInImages::new();
        google_images.script().charge(Cost::from_micros(67_000));
        google_images.script().bill_as(Provider::Google, None);
        Self {
            fal_images: StandInImages::new(),
            fal_video: StandInVideo::new(),
            google_images,
            omni: OmniStandIn::new(),
        }
    }

    fn providers(&self) -> Providers {
        Providers {
            images: Arc::new(
                ImageRouter::new()
                    .with(MediaProvider::Fal, Arc::new(self.fal_images.clone()))
                    .with(MediaProvider::Google, Arc::new(self.google_images.clone())),
            ),
            video: Arc::new(
                VideoRouter::new()
                    .with(MediaProvider::Fal, Arc::new(self.fal_video.clone()))
                    .with(MediaProvider::Google, Arc::new(self.omni.clone())),
            ),
            ..Providers::stand_ins()
        }
    }
}

/// Omni Flash at 360p: $0.023 for each second asked for, the Scene's
/// length rounded up to a whole second, at least 3 s.
fn omni_360p_price(duration: Duration) -> Cost {
    let seconds = duration.as_secs_f64().ceil().max(3.0) as i64;
    Cost::from_micros(23_000 * seconds)
}

#[tokio::test]
async fn a_niche_on_nano_banana_2_and_omni_flash_makes_its_motion_clips_with_google() {
    let routed = Routed::new();
    let harness = studio_with(routed.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                image_model: NANO_BANANA_2.into(),
                video_model: Some(OMNI_360P.into()),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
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

    // The Video Budget estimate plans every Scene's clip at Omni Flash's
    // price for its length.
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert!(!storyboard.scenes.is_empty());
    let mut planned = Cost::ZERO;
    for scene in &storyboard.scenes {
        assert_eq!(scene.visual_kind, VisualKind::MotionClip, "{scene:?}");
        assert!(scene.duration <= Duration::from_secs(15), "one clip each");
        assert_eq!(
            scene.motion_clip_cost,
            omni_360p_price(scene.duration),
            "{scene:?}"
        );
        planned += scene.motion_clip_cost;
    }
    assert_eq!(storyboard.estimated_cost, planned + storyboard.music_cost);

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(production.final_video.is_some());
    assert!(
        routed.fal_images.requests().is_empty(),
        "nothing goes to fal.ai"
    );
    assert!(
        routed.fal_video.requests().is_empty(),
        "nothing goes to fal.ai"
    );
    let clips = routed.omni.clips.requests();
    assert_eq!(clips.len(), storyboard.scenes.len(), "one clip a Scene");
    assert!(
        clips
            .iter()
            .all(|request| request.model == "gemini-omni-1.2-flash@360p"),
        "the Google adapter gets its own model id: {:?}",
        clips.iter().map(|r| &r.model).collect::<Vec<_>>()
    );
    let charged: Vec<_> = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Video)
        .map(|entry| (entry.charge.provider, entry.charge.cost))
        .collect();
    let expected: Vec<_> = storyboard
        .scenes
        .iter()
        .map(|scene| (Provider::Google, omni_360p_price(scene.duration)))
        .collect();
    assert_eq!(
        charged, expected,
        "each clip charged to Google at its list price"
    );
}

#[tokio::test]
async fn both_omni_flash_resolutions_can_be_chosen_and_other_google_video_models_cannot() {
    let harness = studio_with(Providers::stand_ins()).await;
    let niche = short_niche(&harness.studio).await;

    for model in [OMNI_360P, OMNI_720P] {
        harness
            .studio
            .edit_niche_style(
                niche,
                NicheStyle {
                    video_model: Some(model.into()),
                    ..NicheStyle::default()
                },
            )
            .await
            .unwrap();
        let style = harness.studio.niche(niche).await.unwrap().unwrap().style;
        assert_eq!(style.video_model.as_deref(), Some(model));
        assert_eq!(style.video_provider(), Provider::Google);
    }
    let refused = harness
        .studio
        .edit_niche_style(
            niche,
            NicheStyle {
                video_model: Some("google:gemini-omni-1.2-flash@1080p".into()),
                ..NicheStyle::default()
            },
        )
        .await;
    assert!(refused.is_err(), "{refused:?}");
}

#[tokio::test]
async fn the_video_picker_offers_omni_flash_under_google_gemini_with_its_estimates() {
    let (_db, pool) = TestDb::migrated().await;
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new());

    let choices = studio.media_model_choices().await.unwrap();

    let google = choices
        .video
        .iter()
        .find(|group| group.provider == MediaProvider::Google)
        .expect("a Google Gemini video group");
    assert_eq!(google.account, None, "no Google account saved yet");
    let offered: Vec<(&str, &str, Cost)> = google
        .models
        .iter()
        .map(|model| (model.id, model.name, model.estimate))
        .collect();
    // Per 5 s clip: $0.023 a second at 360p, $0.07 at 720p.
    assert_eq!(
        offered,
        vec![
            (OMNI_360P, "Omni Flash 360p", Cost::from_micros(115_000)),
            (OMNI_720P, "Omni Flash 720p", Cost::from_cents(35)),
        ]
    );
}
