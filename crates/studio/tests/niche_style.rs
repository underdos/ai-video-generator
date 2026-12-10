//! A Niche's style and voice settings, the editor's *Gaya & Suara* tab
//! (spec #1, US 12, 13, 18, 19, 80): visual style, image model, Narrator
//! voice, Captions, and the local music library. Driven through Studio.

use db::testing::TestDb;
use studio::{
    CaptionStyle, IMAGE_MODELS, NarratorVoice, NicheId, NicheSettings, NicheStyle,
    NicheStyleProblem, QualityCheckSettings, SaveNicheStyleError, Studio, VIDEO_MODELS,
    VisualStyle,
};

async fn studio() -> (TestDb, Studio) {
    let (test_db, pool) = TestDb::migrated().await;
    (test_db, Studio::new(pool))
}

fn horror() -> NicheSettings {
    NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    }
}

#[tokio::test]
async fn a_new_niche_has_the_default_style() {
    let (_db, studio) = studio().await;

    let id = studio.create_niche(horror()).await.unwrap();

    let niche = studio.niche(id).await.unwrap().unwrap();
    assert_eq!(niche.style, NicheStyle::default());
    assert_eq!(niche.style.visual_style, VisualStyle::CinematicDark);
    assert_eq!(niche.style.image_model, "runware:bytedance:seedream@5.5");
    assert_eq!(niche.style.narrator_voice, None);
    assert!(niche.style.captions);
    assert_eq!(niche.style.caption_style, CaptionStyle::BoldPop);
    assert_eq!(niche.style.music_folder, None);
}

#[tokio::test]
async fn the_style_of_a_niche_is_stored_per_niche() {
    let (_db, studio) = studio().await;
    let horror_id = studio.create_niche(horror()).await.unwrap();
    let other_id = studio
        .create_niche(NicheSettings {
            name: "Sejarah Singkat".into(),
            ..horror()
        })
        .await
        .unwrap();
    let style = NicheStyle {
        visual_style: VisualStyle::AnimeNoir,
        image_model: "fal:fal-ai/flux/schnell".into(),
        narrator_voice: Some(NarratorVoice {
            id: "elevenlabs:pNInz6obpgDQGcFmaJgB".into(),
            name: "Budi".into(),
        }),
        captions: false,
        caption_style: CaptionStyle::Karaoke,
        music_folder: None,
        video_model: Some(VIDEO_MODELS[2].id.into()),
        quality_check: QualityCheckSettings {
            enabled: false,
            max_attempts: 2,
        },
        visual_source: studio::VisualSource::Coded,
        coded_look: studio::coded_look::presets()[3].look.clone(),
    };

    studio
        .edit_niche_style(horror_id, style.clone())
        .await
        .unwrap();

    let horror = studio.niche(horror_id).await.unwrap().unwrap();
    assert_eq!(horror.style, style);
    let listed = studio.niches().await.unwrap();
    assert_eq!(listed[0].style, style);
    let other = studio.niche(other_id).await.unwrap().unwrap();
    assert_eq!(other.style, NicheStyle::default());
}

#[tokio::test]
async fn editing_the_general_settings_keeps_the_style() {
    let (_db, studio) = studio().await;
    let id = studio.create_niche(horror()).await.unwrap();
    let style = NicheStyle {
        visual_style: VisualStyle::Documentary,
        caption_style: CaptionStyle::Minimal,
        ..NicheStyle::default()
    };
    studio.edit_niche_style(id, style.clone()).await.unwrap();

    studio
        .edit_niche(
            id,
            NicheSettings {
                name: "Horor Nusantara".into(),
                ..horror()
            },
        )
        .await
        .unwrap();

    assert_eq!(studio.niche(id).await.unwrap().unwrap().style, style);
}

#[tokio::test]
async fn the_style_of_a_missing_niche_is_not_saved() {
    let (_db, studio) = studio().await;

    let result = studio
        .edit_niche_style(NicheId::from(404), NicheStyle::default())
        .await;

    assert!(matches!(result, Err(SaveNicheStyleError::NotFound)));
}

#[tokio::test]
async fn only_offered_image_models_are_stored() {
    let (_db, studio) = studio().await;
    let id = studio.create_niche(horror()).await.unwrap();
    for model in IMAGE_MODELS {
        let style = NicheStyle {
            image_model: model.id.to_owned(),
            ..NicheStyle::default()
        };
        studio.edit_niche_style(id, style).await.unwrap();
    }

    let result = studio
        .edit_niche_style(
            id,
            NicheStyle {
                image_model: "fal-ai/unknown-model".into(),
                ..NicheStyle::default()
            },
        )
        .await;

    match result {
        Err(SaveNicheStyleError::Invalid(problems)) => {
            assert_eq!(problems, vec![NicheStyleProblem::UnknownImageModel]);
        }
        other => panic!("expected the image model to be refused, got {other:?}"),
    }
    let stored = studio.niche(id).await.unwrap().unwrap().style.image_model;
    assert_eq!(stored, IMAGE_MODELS[IMAGE_MODELS.len() - 1].id);
}

#[tokio::test]
async fn a_niche_makes_motion_clips_with_an_offered_video_model_or_none() {
    let (_db, studio) = studio().await;
    let id = studio.create_niche(horror()).await.unwrap();
    assert_eq!(
        studio.niche(id).await.unwrap().unwrap().style.video_model,
        Some(VIDEO_MODELS[0].id.to_owned()),
        "new Niches make Motion Clips"
    );
    for video_model in VIDEO_MODELS
        .iter()
        .map(|model| Some(model.id.to_owned()))
        .chain([None])
    {
        let style = NicheStyle {
            video_model: video_model.clone(),
            ..NicheStyle::default()
        };
        studio.edit_niche_style(id, style).await.unwrap();
        let stored = studio.niche(id).await.unwrap().unwrap().style.video_model;
        assert_eq!(stored, video_model);
    }

    let result = studio
        .edit_niche_style(
            id,
            NicheStyle {
                video_model: Some("fal-ai/unknown-video".into()),
                ..NicheStyle::default()
            },
        )
        .await;

    match result {
        Err(SaveNicheStyleError::Invalid(problems)) => {
            assert_eq!(problems, vec![NicheStyleProblem::UnknownVideoModel]);
        }
        other => panic!("expected the video model to be refused, got {other:?}"),
    }
}

#[tokio::test]
async fn a_new_niche_quality_checks_its_scenes_with_three_attempts_and_the_operator_can_change_it()
{
    let (_db, studio) = studio().await;
    let id = studio.create_niche(horror()).await.unwrap();
    assert_eq!(
        studio.niche(id).await.unwrap().unwrap().style.quality_check,
        QualityCheckSettings {
            enabled: true,
            max_attempts: 3
        }
    );

    for max_attempts in [0, 6] {
        let result = studio
            .edit_niche_style(
                id,
                NicheStyle {
                    quality_check: QualityCheckSettings {
                        enabled: true,
                        max_attempts,
                    },
                    ..NicheStyle::default()
                },
            )
            .await;
        match result {
            Err(SaveNicheStyleError::Invalid(problems)) => assert_eq!(
                problems,
                vec![NicheStyleProblem::QualityCheckAttemptsOutOfRange]
            ),
            other => panic!("expected {max_attempts} attempts to be refused, got {other:?}"),
        }
    }

    let off = QualityCheckSettings {
        enabled: false,
        max_attempts: 5,
    };
    studio
        .edit_niche_style(
            id,
            NicheStyle {
                quality_check: off,
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        studio.niche(id).await.unwrap().unwrap().style.quality_check,
        off
    );
}
