//! Seam 1: Google Gemini stills (spec #54, US 9–11, 14, 15). A Niche on
//! Nano Banana 2 makes its stills and its Character stills with Google,
//! needs no fal.ai account, and goes through the same Storyboard Gate and
//! Compositor as a fal.ai Niche. The model picker offers both sizes under
//! the Google Gemini group.

mod common;

use std::sync::Arc;

use common::{short_niche, studio_with, work_through_gates};
use db::testing::TestDb;
use providers::image::ImageRouter;
use providers::keys::StandInKeyValidator;
use providers::media_model::MediaProvider;
use providers::stand_in::{StandInImages, StandInWriter};
use providers::{Cost, Providers};
use studio::{
    Capability, MasterKey, NicheStyle, NicheStyleProblem, ProductionStatus, Provider,
    SaveNicheStyleError, StartProduction, Studio,
};

const NANO_BANANA_2: &str = "google:gemini-3.1-flash-image@1K";
const NANO_BANANA_2_HEMAT: &str = "google:gemini-3.1-flash-image@0.5K";

/// Real providers with the image router as the app wires it: the fal.ai
/// stand-in behind `fal:`, the Google stand-in (billing as Google at Nano
/// Banana 2's 1K price) behind `google:`.
struct Routed {
    writer: StandInWriter,
    fal: StandInImages,
    google: StandInImages,
}

impl Routed {
    fn new() -> Self {
        let google = StandInImages::new();
        google.script().charge(Cost::from_micros(67_000));
        google.script().bill_as(Provider::Google, None);
        Self {
            writer: StandInWriter::new(),
            fal: StandInImages::new(),
            google,
        }
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            images: Arc::new(
                ImageRouter::new()
                    .with(MediaProvider::Fal, Arc::new(self.fal.clone()))
                    .with(MediaProvider::Google, Arc::new(self.google.clone())),
            ),
            ..Providers::stand_ins()
        }
    }
}

#[tokio::test]
async fn a_niche_on_nano_banana_2_makes_every_still_and_character_still_with_google() {
    let routed = Routed::new();
    // The Narrator and two new Characters, who get Character References.
    routed.writer.set_speakers(vec![
        None,
        Some("Penumpang".into()),
        Some("Pak Darto".into()),
        None,
    ]);
    let harness = studio_with(routed.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                image_model: NANO_BANANA_2.into(),
                // Animated Stills only: the Niche needs no fal.ai account.
                video_model: None,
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

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(production.final_video.is_some());
    assert!(routed.fal.requests().is_empty(), "nothing goes to fal.ai");
    let requests = routed.google.requests();
    assert!(
        requests
            .iter()
            .all(|request| request.model == "gemini-3.1-flash-image@1K"),
        "the Google adapter gets its own model id, Character stills included: {:?}",
        requests.iter().map(|r| &r.model).collect::<Vec<_>>()
    );
    assert!(
        requests
            .iter()
            .any(|request| !request.references.is_empty()),
        "Character stills are made by Nano Banana 2 from their references"
    );
    let images: Vec<_> = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Image)
        .collect();
    assert_eq!(images.len(), requests.len(), "every image is charged");
    assert!(
        images
            .iter()
            .all(|entry| entry.charge.provider == Provider::Google
                && entry.charge.cost == Cost::from_micros(67_000)),
        "charged to Google at its list price: {images:?}"
    );
}

#[tokio::test]
async fn both_nano_banana_2_sizes_can_be_chosen_and_other_google_models_cannot() {
    let harness = studio_with(Providers::stand_ins()).await;
    let niche = short_niche(&harness.studio).await;

    for model in [NANO_BANANA_2, NANO_BANANA_2_HEMAT] {
        harness
            .studio
            .edit_niche_style(
                niche,
                NicheStyle {
                    image_model: model.into(),
                    ..NicheStyle::default()
                },
            )
            .await
            .unwrap();
        let style = harness.studio.niche(niche).await.unwrap().unwrap().style;
        assert_eq!(style.image_model, model);
    }
    let refused = harness
        .studio
        .edit_niche_style(
            niche,
            NicheStyle {
                image_model: "google:gemini-3.1-flash-image@4K".into(),
                ..NicheStyle::default()
            },
        )
        .await;
    assert!(
        matches!(
            &refused,
            Err(SaveNicheStyleError::Invalid(problems))
                if problems.contains(&NicheStyleProblem::UnknownImageModel)
        ),
        "{refused:?}"
    );
}

#[tokio::test]
async fn the_model_picker_offers_nano_banana_2_under_google_gemini_with_its_estimates() {
    let (_db, pool) = TestDb::migrated().await;
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new());

    let choices = studio.media_model_choices().await.unwrap();

    let google = choices
        .images
        .iter()
        .find(|group| group.provider == MediaProvider::Google)
        .expect("a Google Gemini group");
    assert_eq!(google.account, None, "no Google account saved yet");
    let offered: Vec<(&str, &str, Cost)> = google
        .models
        .iter()
        .map(|model| (model.id, model.name, model.estimate))
        .collect();
    // Per video: 10 stills at $0.067 (1K) or $0.045 (0.5K), Character
    // stills included.
    assert_eq!(
        offered,
        vec![
            (NANO_BANANA_2, "Nano Banana 2", Cost::from_cents(67)),
            (
                NANO_BANANA_2_HEMAT,
                "Nano Banana 2 · hemat",
                Cost::from_cents(45)
            ),
        ]
    );
    assert!(
        choices
            .video
            .iter()
            .all(|group| group.provider != MediaProvider::Google),
        "no Google video models yet, so no empty group"
    );

    studio
        .save_api_key(Provider::Google, "AIzaSyD-test-0123456789abcdefXk2Q")
        .await
        .unwrap();
    let choices = studio.media_model_choices().await.unwrap();
    let google = choices
        .images
        .iter()
        .find(|group| group.provider == MediaProvider::Google)
        .unwrap();
    assert_eq!(google.account.as_deref(), Some("Utama"));
}
