//! Seam 1: Runware stills (spec #64, US 4, 5, 7, 10). New Niches make
//! their stills with Seedream 5.5 on Runware; existing Niches keep their
//! model. A Niche on a Runware image model makes its plain and Character
//! stills with that one model. The picker offers both Seedream models
//! under a Runware group, first, with their estimates per video.

mod common;

use std::sync::Arc;

use common::{TempDir, short_niche, studio_with, work_through_gates};
use db::testing::TestDb;
use providers::image::{ImageRouter, RunwareImages};
use providers::keys::{ProviderEndpoints, StandInKeyValidator};
use providers::media_model::MediaProvider;
use providers::stand_in::{StandInImages, StandInWriter};
use providers::{Cost, Providers};
use studio::{
    AssetStore, Capability, ManualClock, MasterKey, NicheSettings, NicheStyle, ProductionStatus,
    Provider, StartProduction, Studio,
};

const SEEDREAM_5_5: &str = "runware:bytedance:seedream@5.5";
const SEEDREAM_5_0_FLASH: &str = "runware:bytedance:seedream@5.0-flash";

fn start(niche: studio::NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: "Bus hantu jurusan Bekasi yang lewat tengah malam.".into(),
        format: None,
        video_budget: None,
        narrator_voice: None,
        dry_run: false,
    }
}

#[tokio::test]
async fn a_new_niche_makes_its_stills_with_seedream_5_5_on_runware() {
    let harness = studio_with(Providers::stand_ins()).await;

    let niche = short_niche(&harness.studio).await;

    let style = harness.studio.niche(niche).await.unwrap().unwrap().style;
    assert_eq!(style.image_model, SEEDREAM_5_5);
    assert_eq!(style.image_provider(), Provider::Runware);
    assert_eq!(NicheStyle::default().image_model, SEEDREAM_5_5);
}

#[tokio::test]
async fn existing_niches_keep_their_image_model() {
    let (_db, pool) = TestDb::migrated_before("runware default image model").await;
    let assets = TempDir::new();
    let studio = Studio::new(pool.clone())
        .with_clock(ManualClock::starting_now())
        .with_assets(AssetStore::new(assets.path()));
    // One Niche on the earlier default, one that chose Nano Banana 2.
    let on_default = short_niche(&studio).await;
    let on_google = studio
        .create_niche(NicheSettings {
            name: "Sejarah Singkat".into(),
            content_direction: "Sejarah Nusantara dalam satu menit.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    sqlx::query("UPDATE niches SET image_model = $2 WHERE id = $1")
        .bind(on_google.get())
        .bind("google:gemini-3.1-flash-image@0.5K")
        .execute(&pool)
        .await
        .unwrap();

    db::migrate(&pool).await.unwrap();

    let image_model = async |id| studio.niche(id).await.unwrap().unwrap().style.image_model;
    assert_eq!(image_model(on_default).await, "fal:fal-ai/flux-2");
    assert_eq!(
        image_model(on_google).await,
        "google:gemini-3.1-flash-image@0.5K"
    );
    let new_niche = studio
        .create_niche(NicheSettings {
            name: "Misteri Laut".into(),
            content_direction: "Kisah misteri dari laut Nusantara.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    assert_eq!(image_model(new_niche).await, SEEDREAM_5_5);
}

#[tokio::test]
async fn a_niche_on_seedream_makes_every_still_and_character_still_with_runware() {
    let writer = StandInWriter::new();
    // The Narrator and two new Characters, who get Character References.
    writer.set_speakers(vec![
        None,
        Some("Penumpang".into()),
        Some("Pak Darto".into()),
        None,
    ]);
    let fal = StandInImages::new();
    let runware = StandInImages::new();
    runware.script().charge(Cost::from_micros(19_260));
    runware.script().bill_as(Provider::Runware, None);
    let providers = Providers {
        writer: Arc::new(writer),
        images: Arc::new(
            ImageRouter::new()
                .with(MediaProvider::Fal, Arc::new(fal.clone()))
                .with(MediaProvider::Runware, Arc::new(runware.clone())),
        ),
        ..Providers::stand_ins()
    };
    let harness = studio_with(providers).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                image_model: SEEDREAM_5_0_FLASH.into(),
                // Animated Stills only: the Niche needs no other provider.
                video_model: None,
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    let id = studio.start_production(start(niche)).await.unwrap();

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(fal.requests().is_empty(), "nothing goes to fal.ai");
    let requests = runware.requests();
    assert!(
        requests
            .iter()
            .all(|request| request.model == "bytedance:seedream@5.0-flash"),
        "the Runware adapter gets the AIR, Character stills included: {:?}",
        requests.iter().map(|r| &r.model).collect::<Vec<_>>()
    );
    assert!(
        requests
            .iter()
            .any(|request| !request.references.is_empty()),
        "Character stills are made from their references by the same model"
    );
    let images: Vec<_> = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Image)
        .collect();
    assert_eq!(images.len(), requests.len(), "every still is charged");
    assert!(
        images
            .iter()
            .all(|entry| entry.charge.provider == Provider::Runware),
        "charged to Runware: {images:?}"
    );
}

#[tokio::test]
async fn without_a_runware_account_a_production_on_the_default_stops_saying_so() {
    let (_db, pool) = TestDb::migrated().await;
    let assets = TempDir::new();
    let studio = Studio::new(pool)
        .with_clock(ManualClock::starting_now())
        .with_assets(AssetStore::new(assets.path()))
        .with_master_key(MasterKey::generate());
    // The real adapter, as the app wires it; nothing listens at its
    // endpoint, and nothing may be sent without a key anyway.
    let runware = RunwareImages::new(
        &ProviderEndpoints::all_at("http://127.0.0.1:9"),
        studio.key_store(),
    );
    let studio = studio.with_providers(Providers {
        images: Arc::new(ImageRouter::new().with(MediaProvider::Runware, Arc::new(runware))),
        ..Providers::stand_ins()
    });
    let niche = short_niche(&studio).await;
    let id = studio.start_production(start(niche)).await.unwrap();

    work_through_gates(&studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        production.status,
        ProductionStatus::Failed,
        "{production:?}"
    );
    let error = production.error.unwrap_or_default();
    assert!(
        error.contains("no Runware API key is saved"),
        "a clear no-account error: {error}"
    );
}

#[tokio::test]
async fn the_model_picker_offers_seedream_under_runware_first_with_its_estimates() {
    let (_db, pool) = TestDb::migrated().await;
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new());

    let choices = studio.media_model_choices().await.unwrap();

    let runware = &choices.images[0];
    assert_eq!(runware.provider, MediaProvider::Runware, "Runware first");
    assert_eq!(runware.account, None, "no Runware account saved yet");
    let offered: Vec<(&str, &str, Cost)> = runware
        .models
        .iter()
        .map(|model| (model.id, model.name, model.estimate))
        .collect();
    // Per video: 10 stills, 3 of them Character stills with 2 references.
    // Seedream 5.5: 10 × $0.02 + 6 × $0.008 = $0.248, shown as $0.25.
    // Seedream 5.0 Flash: 10 × $0.01926, references free = $0.1926.
    assert_eq!(
        offered,
        vec![
            (SEEDREAM_5_5, "Seedream 5.5", Cost::from_micros(248_000)),
            (
                SEEDREAM_5_0_FLASH,
                "Seedream 5.0 Flash · hemat",
                Cost::from_micros(192_600)
            ),
        ]
    );
    assert_eq!(runware.models[0].estimate.to_string(), "$0.25");
    assert_eq!(runware.models[1].estimate.to_string(), "$0.19");
    // fal.ai's estimate is unchanged: Seedream 4.5 Edit costs the same
    // whatever the number of references.
    let fal = choices
        .images
        .iter()
        .find(|group| group.provider == MediaProvider::Fal)
        .unwrap();
    assert_eq!(fal.models[0].estimate, Cost::from_micros(288_000));

    studio
        .save_api_key(Provider::Runware, "rw-test-0123456789abcdefrW9t")
        .await
        .unwrap();
    let choices = studio.media_model_choices().await.unwrap();
    assert_eq!(choices.images[0].account.as_deref(), Some("Utama"));
}
