//! Seam 1: Recurring Characters on a Niche (spec #1, US 21, 53, 57) and
//! their Character References.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::research::{IdeaBrief, IdeaDraft};
use providers::stand_in::{StandInImages, StandInWriter};
use providers::writer::{
    FitBrief, PublishKitBrief, PublishKitDraft, StoryBrief, StoryCheck, StoryCheckBrief,
    StoryDraft, Writer,
};
use providers::{Billed, BoxFuture, Cost, ProviderError, Providers};
use studio::{
    CharacterError, CharacterProblem, CharacterSettings, CharacterVoice, NicheId, ReferenceSource,
    StartProduction, Studio,
};

/// A Studio whose real images come from `images`.
async fn studio_drawing_with(images: &StandInImages) -> Harness {
    studio_with(Providers {
        images: Arc::new(images.clone()),
        ..Providers::stand_ins()
    })
    .await
}

fn voice(id: &str, name: &str) -> Option<CharacterVoice> {
    Some(CharacterVoice {
        id: id.into(),
        name: name.into(),
    })
}

fn mbah_sarmi() -> CharacterSettings {
    CharacterSettings {
        name: "Mbah Sarmi".into(),
        look: "Nenek Jawa 70-an, rambut putih disanggul, kebaya cokelat pudar.".into(),
        role: "Membuka setiap cerita dengan bisikan.".into(),
        voice: voice("elevenlabs:voice-ratna", "Ratna"),
    }
}

fn pak_darto() -> CharacterSettings {
    CharacterSettings {
        name: "Pak Darto".into(),
        look: "Sopir bus malam, 50-an, kurus, jaket lusuh.".into(),
        role: "Saksi yang selalu terlambat.".into(),
        voice: voice("voice-budi", "Budi"),
    }
}

async fn niche(studio: &Studio) -> NicheId {
    short_niche(studio).await
}

#[tokio::test]
async fn a_recurring_character_gets_a_character_reference_paid_to_its_niche() {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let h = studio_drawing_with(&images).await;
    let niche = niche(&h.studio).await;

    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .expect("created");

    let created = h.studio.recurring_character(id).await.unwrap().unwrap();
    assert_eq!(created.name, "Mbah Sarmi");
    assert_eq!(created.niche, niche);
    assert_eq!(created.voice, voice("elevenlabs:voice-ratna", "Ratna"));
    assert!(created.reference.generating, "made in the background");
    assert_eq!(created.reference.file, None);

    h.studio.work_until_idle().await.unwrap();

    let made = h.studio.recurring_character(id).await.unwrap().unwrap();
    assert!(!made.reference.generating);
    assert_eq!(made.reference.source, Some(ReferenceSource::Generated));
    assert_eq!(made.reference.error, None);
    let file = h
        .studio
        .character_reference_file(id)
        .await
        .unwrap()
        .expect("stored");
    assert!(std::fs::metadata(&file).unwrap().len() > 0);
    // Drawn from the Character's look, in the Niche's style and model.
    let requests = images.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].prompt.contains("kebaya cokelat pudar"));
    assert!(requests[0].height > requests[0].width, "a portrait");
    let niche_style = h.studio.niche(niche).await.unwrap().unwrap().style;
    assert_eq!(requests[0].model, niche_style.image_model);
    assert_eq!(requests[0].style, niche_style.visual_style.prompt());
    // Charged to the Niche, outside any Production.
    let spending = h.studio.monthly_spending().await.unwrap();
    assert_eq!(spending.spent, Cost::from_cents(4));
    let report = h.studio.spending_report().await.unwrap();
    assert_eq!(report.per_niche.len(), 1);
    assert_eq!(report.per_niche[0].spent, Cost::from_cents(4));
}

#[tokio::test]
async fn recurring_characters_are_listed_per_niche_in_the_order_they_were_made() {
    let h = common::studio().await;
    let horror = niche(&h.studio).await;
    let other = niche(&h.studio).await;
    h.studio
        .create_recurring_character(horror, mbah_sarmi())
        .await
        .unwrap();
    h.studio
        .create_recurring_character(horror, pak_darto())
        .await
        .unwrap();
    h.studio
        .create_recurring_character(other, mbah_sarmi())
        .await
        .expect("names are per Niche");

    let names: Vec<String> = h
        .studio
        .recurring_characters(horror)
        .await
        .unwrap()
        .into_iter()
        .map(|character| character.name)
        .collect();

    assert_eq!(names, ["Mbah Sarmi", "Pak Darto"]);
}

#[tokio::test]
async fn a_recurring_character_needs_a_name_a_look_and_its_own_voice() {
    let h = common::studio().await;
    let niche = niche(&h.studio).await;
    h.studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();

    let blank = CharacterSettings {
        name: "  ".into(),
        look: String::new(),
        role: String::new(),
        voice: None,
    };
    let Err(CharacterError::Invalid(problems)) =
        h.studio.create_recurring_character(niche, blank).await
    else {
        panic!("blank settings are refused");
    };
    assert_eq!(
        problems,
        [
            CharacterProblem::NameMissing,
            CharacterProblem::LookMissing,
            CharacterProblem::VoiceMissing,
        ]
    );

    let twin = CharacterSettings {
        name: "mbah sarmi".into(),
        ..pak_darto()
    };
    let Err(CharacterError::Invalid(problems)) =
        h.studio.create_recurring_character(niche, twin).await
    else {
        panic!("a second Mbah Sarmi is refused");
    };
    assert_eq!(problems, [CharacterProblem::NameTaken]);

    let same_voice = CharacterSettings {
        voice: voice("elevenlabs:voice-ratna", "Ratna"),
        ..pak_darto()
    };
    let Err(CharacterError::Invalid(problems)) =
        h.studio.create_recurring_character(niche, same_voice).await
    else {
        panic!("a voice already taken is refused");
    };
    assert_eq!(
        problems,
        [CharacterProblem::VoiceTaken {
            by: "Mbah Sarmi".into()
        }]
    );

    let missing = h
        .studio
        .create_recurring_character(NicheId::from(9_999), pak_darto())
        .await;
    assert!(matches!(missing, Err(CharacterError::NicheNotFound)));
    assert_eq!(h.studio.recurring_characters(niche).await.unwrap().len(), 1);
}

#[tokio::test]
async fn editing_a_recurring_character_keeps_its_character_reference() {
    let images = StandInImages::new();
    let h = studio_drawing_with(&images).await;
    let niche = niche(&h.studio).await;
    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();
    h.studio.work_until_idle().await.unwrap();
    let before = h.studio.character_reference_file(id).await.unwrap();

    h.studio
        .edit_recurring_character(
            id,
            CharacterSettings {
                role: "Narator penampakan.".into(),
                voice: voice("elevenlabs:voice-sekar", "Sekar"),
                ..mbah_sarmi()
            },
        )
        .await
        .expect("edited");
    h.studio.work_until_idle().await.unwrap();

    let edited = h.studio.recurring_character(id).await.unwrap().unwrap();
    assert_eq!(edited.role, "Narator penampakan.");
    assert_eq!(edited.voice, voice("elevenlabs:voice-sekar", "Sekar"));
    assert_eq!(h.studio.character_reference_file(id).await.unwrap(), before);
    assert_eq!(images.requests().len(), 1, "no new reference");

    // Its own name and voice are not "taken".
    h.studio
        .edit_recurring_character(id, mbah_sarmi())
        .await
        .expect("saved unchanged");
}

#[tokio::test]
async fn a_deleted_recurring_character_and_its_reference_are_gone() {
    let h = common::studio().await;
    let niche = niche(&h.studio).await;
    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();
    h.studio.work_until_idle().await.unwrap();
    let file = h
        .studio
        .character_reference_file(id)
        .await
        .unwrap()
        .unwrap();

    h.studio
        .delete_recurring_character(id)
        .await
        .expect("deleted");

    assert!(h.studio.recurring_character(id).await.unwrap().is_none());
    assert!(
        h.studio
            .recurring_characters(niche)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!file.exists());
    assert!(matches!(
        h.studio.delete_recurring_character(id).await,
        Err(CharacterError::NotFound)
    ));
}

#[tokio::test]
async fn deleting_a_recurring_character_while_its_reference_is_made_drops_the_reference() {
    let h = common::studio().await;
    let niche = niche(&h.studio).await;
    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();

    h.studio.delete_recurring_character(id).await.unwrap();
    h.studio.work_until_idle().await.unwrap();

    assert!(h.studio.recurring_character(id).await.unwrap().is_none());
    assert_eq!(h.studio.character_reference_file(id).await.unwrap(), None);
}

#[tokio::test]
async fn regenerating_replaces_the_character_reference_and_is_paid_again() {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let h = studio_drawing_with(&images).await;
    let niche = niche(&h.studio).await;
    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();
    h.studio.work_until_idle().await.unwrap();
    let first = h
        .studio
        .character_reference_file(id)
        .await
        .unwrap()
        .unwrap();

    h.studio
        .regenerate_character_reference(id)
        .await
        .expect("asked");
    assert!(matches!(
        h.studio.regenerate_character_reference(id).await,
        Err(CharacterError::Generating)
    ));
    assert!(
        h.studio
            .recurring_character(id)
            .await
            .unwrap()
            .unwrap()
            .reference
            .generating
    );
    h.studio.work_until_idle().await.unwrap();

    let second = h
        .studio
        .character_reference_file(id)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(second, first);
    assert!(second.exists());
    assert!(!first.exists(), "the old reference is removed");
    assert_eq!(images.requests().len(), 2);
    assert_eq!(
        h.studio.monthly_spending().await.unwrap().spent,
        Cost::from_cents(8)
    );
}

#[tokio::test]
async fn a_reference_that_cannot_be_made_says_why_and_can_be_asked_for_again() {
    let images = StandInImages::new();
    images
        .script()
        .fail_next(1, ProviderError::fatal("model refused the prompt"));
    let h = studio_drawing_with(&images).await;
    let niche = niche(&h.studio).await;
    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();

    h.studio.work_until_idle().await.unwrap();

    let failed = h.studio.recurring_character(id).await.unwrap().unwrap();
    assert!(!failed.reference.generating);
    assert!(
        failed
            .reference
            .error
            .as_deref()
            .is_some_and(|error| error.contains("model refused the prompt")),
        "{:?}",
        failed.reference.error
    );
    assert_eq!(failed.reference.file, None);

    h.studio.regenerate_character_reference(id).await.unwrap();
    h.studio.work_until_idle().await.unwrap();

    let made = h.studio.recurring_character(id).await.unwrap().unwrap();
    assert_eq!(made.reference.error, None);
    assert!(made.reference.file.is_some());
}

#[tokio::test]
async fn a_reference_retries_when_the_image_model_is_briefly_unavailable() {
    let images = StandInImages::new();
    images
        .script()
        .fail_next(1, ProviderError::retryable("fal.ai is busy"));
    let h = studio_drawing_with(&images).await;
    let niche = niche(&h.studio).await;
    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();

    h.studio.work_until_idle().await.unwrap();
    assert!(
        h.studio
            .recurring_character(id)
            .await
            .unwrap()
            .unwrap()
            .reference
            .generating,
        "still being made"
    );
    h.clock.advance(time::Duration::minutes(1));
    h.studio.work_until_idle().await.unwrap();

    let made = h.studio.recurring_character(id).await.unwrap().unwrap();
    assert!(!made.reference.generating);
    assert!(made.reference.file.is_some());
}

/// A tiny but real PNG: the 8-byte signature and an IHDR chunk.
fn png() -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(&[0, 0, 0, 13]);
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    bytes.extend_from_slice(&[0x90, 0x77, 0x53, 0xDE]);
    bytes
}

#[tokio::test]
async fn an_uploaded_image_replaces_the_character_reference_for_free() {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let h = studio_drawing_with(&images).await;
    let niche = niche(&h.studio).await;
    let id = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();
    assert!(
        matches!(
            h.studio.upload_character_reference(id, &png()).await,
            Err(CharacterError::Generating)
        ),
        "not while one is being made"
    );
    h.studio.work_until_idle().await.unwrap();
    let generated = h
        .studio
        .character_reference_file(id)
        .await
        .unwrap()
        .unwrap();

    h.studio
        .upload_character_reference(id, &png())
        .await
        .expect("uploaded");

    let uploaded = h.studio.recurring_character(id).await.unwrap().unwrap();
    assert_eq!(uploaded.reference.source, Some(ReferenceSource::Uploaded));
    let file = h
        .studio
        .character_reference_file(id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), png());
    assert_eq!(file.extension().unwrap(), "png");
    assert!(!generated.exists());
    assert_eq!(
        h.studio.monthly_spending().await.unwrap().spent,
        Cost::from_cents(4),
        "only the generated one was paid for"
    );

    assert!(matches!(
        h.studio
            .upload_character_reference(id, b"%PDF-1.7 not an image")
            .await,
        Err(CharacterError::UnsupportedImage)
    ));
    assert_eq!(
        h.studio.character_reference_file(id).await.unwrap(),
        Some(file)
    );
}

/// Stands in for the writer, giving Mbah Sarmi the first Line of every
/// Story whose Idea mentions her.
struct CastingWriter(StandInWriter);

impl Writer for CastingWriter {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(async move {
            let mut billed = self.0.write_story(brief).await?;
            if brief.idea.contains("Mbah Sarmi") {
                billed.value.scenes[0].lines[0].character = Some("Mbah Sarmi".into());
            }
            Ok(billed)
        })
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        self.0.check_story(brief)
    }

    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        self.0.fit_story(brief)
    }

    fn write_scene_briefs<'a>(
        &'a self,
        brief: &'a providers::writer::SceneBriefsBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<providers::writer::SceneBriefDraft>>, ProviderError>> {
        self.0.write_scene_briefs(brief)
    }

    fn write_scene_code<'a>(
        &'a self,
        brief: &'a providers::writer::SceneCodeBrief,
    ) -> BoxFuture<'a, Result<Billed<providers::writer::SceneCode>, ProviderError>> {
        self.0.write_scene_code(brief)
    }

    fn fix_scene_code<'a>(
        &'a self,
        fix: &'a providers::writer::SceneCodeFix,
    ) -> BoxFuture<'a, Result<Billed<providers::writer::SceneCode>, ProviderError>> {
        self.0.fix_scene_code(fix)
    }

    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        self.0.write_publish_kit(brief)
    }

    fn propose_ideas<'a>(
        &'a self,
        brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        self.0.propose_ideas(brief)
    }
}

#[tokio::test]
async fn usage_counts_the_niches_videos_a_recurring_character_speaks_in() {
    let h = studio_with(Providers {
        writer: Arc::new(CastingWriter(StandInWriter::new())),
        ..Providers::stand_ins()
    })
    .await;
    let niche = niche(&h.studio).await;
    let sarmi = h
        .studio
        .create_recurring_character(niche, mbah_sarmi())
        .await
        .unwrap();
    let darto = h
        .studio
        .create_recurring_character(niche, pak_darto())
        .await
        .unwrap();
    for idea in [
        "Mbah Sarmi dan pohon beringin",
        "Bus malam terakhir",
        "Mbah Sarmi di pasar malam",
    ] {
        let id = h
            .studio
            .start_production(StartProduction {
                niche,
                idea: idea.into(),
                format: None,
                video_budget: None,
                dry_run: false,
                narrator_voice: None,
            })
            .await
            .unwrap();
        common::work_to_storyboard_gate(&h.studio, id).await;
    }

    let sarmi = h.studio.recurring_character(sarmi).await.unwrap().unwrap();
    assert_eq!((sarmi.usage.videos, sarmi.usage.of_videos), (2, 3));
    let darto = h.studio.recurring_character(darto).await.unwrap().unwrap();
    assert_eq!((darto.usage.videos, darto.usage.of_videos), (0, 3));
}
