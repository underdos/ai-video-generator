//! Seam 1: Character References in the Storyboard (spec #1, US 56, 57).
//! Before the stills, every new Character of the Story gets a Character
//! Reference; Recurring Characters reuse theirs, locked. Every still is made
//! with the references of the Characters in its Scene, so they look the
//! same throughout. At the Storyboard Gate a new Character's reference can
//! be made again, which redraws the stills it is in.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with, work_to_storyboard_gate};
use providers::image::ImageRequest;
use providers::stand_in::{StandInImages, StandInWriter};
use providers::{Cost, Providers};
use studio::{
    Capability, CharacterId, CharacterSettings, CharacterVoice, NewCharacterId, NicheId,
    ProductionId, ReferenceKind, StartProduction, Storyboard, StoryboardCharacter,
    StoryboardGateError, Studio,
};

const IDEA: &str = "Bus hantu jurusan Bekasi yang lewat tengah malam.";

/// Real (not Dry Run) providers: stand-ins the test can script and inspect.
struct Scripted {
    writer: StandInWriter,
    images: StandInImages,
}

impl Scripted {
    fn new() -> Self {
        let images = StandInImages::new();
        images.script().charge(Cost::from_cents(4));
        Self {
            writer: StandInWriter::new(),
            images,
        }
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            images: Arc::new(self.images.clone()),
            ..Providers::stand_ins()
        }
    }

    async fn harness(&self) -> Harness {
        studio_with(self.providers()).await
    }
}

/// A 15 s Niche with the Recurring Character Mbah Sarmi, whose Character
/// Reference is already made.
async fn niche_with_mbah_sarmi(studio: &Studio) -> (NicheId, CharacterId) {
    let niche = short_niche(studio).await;
    let character = studio
        .create_recurring_character(
            niche,
            CharacterSettings {
                name: "Mbah Sarmi".into(),
                look: "Nenek Jawa 70-an, rambut putih disanggul, kebaya cokelat pudar.".into(),
                role: "Membuka setiap cerita dengan bisikan.".into(),
                voice: Some(CharacterVoice {
                    id: "voice-ratna".into(),
                    name: "Ratna".into(),
                }),
            },
        )
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    assert!(
        studio
            .character_reference_file(character)
            .await
            .unwrap()
            .is_some(),
        "Mbah Sarmi's Character Reference is made"
    );
    (niche, character)
}

/// The stand-in writer's 15 s Story has four Scenes of one Line each: the
/// Narrator, Mbah Sarmi, and two new Characters.
fn dialogue(writer: &StandInWriter) {
    writer.set_speakers(vec![
        None,
        Some("Mbah Sarmi".into()),
        Some("Penumpang".into()),
        Some("Pak Darto".into()),
    ]);
}

async fn start(studio: &Studio, niche: NicheId, idea: &str) -> ProductionId {
    let id = studio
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
    work_to_storyboard_gate(studio, id).await;
    id
}

async fn storyboard(studio: &Studio, id: ProductionId) -> Storyboard {
    let storyboard = studio.storyboard(id).await.unwrap().expect("a Storyboard");
    assert!(storyboard.at_gate, "waits at the Storyboard Gate");
    storyboard
}

fn character<'a>(storyboard: &'a Storyboard, name: &str) -> &'a StoryboardCharacter {
    storyboard
        .characters
        .iter()
        .find(|character| character.name == name)
        .unwrap_or_else(|| panic!("{name} has a Character Reference: {storyboard:?}"))
}

fn new_id(character: &StoryboardCharacter) -> NewCharacterId {
    match character.kind {
        ReferenceKind::New(id) => id,
        ReferenceKind::Recurring(_) => panic!("{} is a new Character", character.name),
    }
}

/// The image of a Character's reference, as stored.
async fn reference_bytes(
    studio: &Studio,
    id: ProductionId,
    character: &StoryboardCharacter,
) -> Vec<u8> {
    let path = match character.kind {
        ReferenceKind::Recurring(recurring) => studio
            .character_reference_file(recurring)
            .await
            .unwrap()
            .expect("a reference file"),
        ReferenceKind::New(_) => {
            let key = character.reference.as_deref().expect("a reference");
            studio
                .production_asset(id, key)
                .await
                .unwrap()
                .expect("a recorded reference")
        }
    };
    std::fs::read(path).unwrap()
}

/// The latest image request for the still of Scene `number`.
fn still_of(requests: &[ImageRequest], number: u32) -> &ImageRequest {
    requests
        .iter()
        .rev()
        .find(|request| request.prompt.starts_with(&format!("Scene {number}:")))
        .unwrap_or_else(|| panic!("Scene {number}'s still was asked for"))
}

fn references(request: &ImageRequest) -> Vec<Vec<u8>> {
    request
        .references
        .iter()
        .map(|media| media.bytes.clone())
        .collect()
}

fn reference_charges(entries: &[studio::SpendingEntry]) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| entry.charge.note.starts_with("Character Reference"))
        .inspect(|entry| assert_eq!(entry.charge.capability, Capability::Image))
        .map(|entry| entry.charge.note.clone())
        .collect()
}

#[tokio::test]
async fn new_characters_get_character_references_and_recurring_ones_reuse_theirs_locked() {
    let scripted = Scripted::new();
    let harness = scripted.harness().await;
    let studio = &harness.studio;
    let (niche, mbah_sarmi) = niche_with_mbah_sarmi(studio).await;
    let mbah_sarmi_file = studio.character_reference_file(mbah_sarmi).await.unwrap();
    let mbah_sarmi_image = std::fs::read(mbah_sarmi_file.as_ref().unwrap()).unwrap();
    let asked_before = scripted.images.requests().len();
    dialogue(&scripted.writer);

    let id = start(studio, niche, IDEA).await;

    let storyboard = storyboard(studio, id).await;
    let names: Vec<&str> = storyboard
        .characters
        .iter()
        .map(|character| character.name.as_str())
        .collect();
    assert_eq!(names, ["Mbah Sarmi", "Penumpang", "Pak Darto"]);
    let recurring = character(&storyboard, "Mbah Sarmi");
    assert_eq!(recurring.kind, ReferenceKind::Recurring(mbah_sarmi));
    for name in ["Penumpang", "Pak Darto"] {
        let new = character(&storyboard, name);
        new_id(new);
        assert!(new.reference.is_some(), "{new:?}");
        assert!(!new.regenerating);
    }
    // Mbah Sarmi's reference is reused as it was: not made again.
    assert_eq!(
        studio.character_reference_file(mbah_sarmi).await.unwrap(),
        mbah_sarmi_file
    );
    assert_eq!(
        reference_bytes(studio, id, recurring).await,
        mbah_sarmi_image
    );
    // Two new references and four stills.
    assert_eq!(scripted.images.requests().len() - asked_before, 2 + 4);
    let entries = studio.production_spending(id).await.unwrap();
    let mut charges = reference_charges(&entries);
    charges.sort();
    assert_eq!(
        charges,
        [
            "Character Reference · Pak Darto",
            "Character Reference · Penumpang"
        ]
    );
}

#[tokio::test]
async fn every_still_is_made_with_the_references_of_the_characters_in_its_scene() {
    let scripted = Scripted::new();
    let harness = scripted.harness().await;
    let studio = &harness.studio;
    let (niche, _) = niche_with_mbah_sarmi(studio).await;
    dialogue(&scripted.writer);

    let id = start(studio, niche, IDEA).await;

    let storyboard = storyboard(studio, id).await;
    let requests = scripted.images.requests();
    // Scene 1 is the Narrator's alone: no Character to keep.
    assert!(still_of(&requests, 1).references.is_empty());
    for (number, name) in [(2, "Mbah Sarmi"), (3, "Penumpang"), (4, "Pak Darto")] {
        let image = reference_bytes(studio, id, character(&storyboard, name)).await;
        assert_eq!(
            references(still_of(&requests, number)),
            [image],
            "Scene {number} is drawn from {name}'s reference"
        );
        let prompt = &still_of(&requests, number).prompt;
        assert!(prompt.contains(name), "{prompt}");
    }
}

#[tokio::test]
async fn a_character_a_scene_shows_without_speaking_is_drawn_from_its_reference_too() {
    let scripted = Scripted::new();
    let harness = scripted.harness().await;
    let studio = &harness.studio;
    let (niche, _) = niche_with_mbah_sarmi(studio).await;
    dialogue(&scripted.writer);

    // The stand-in writer puts the idea in every Scene's visual description.
    let id = start(
        studio,
        niche,
        "Pak Darto menyetir bus hantu jurusan Bekasi.",
    )
    .await;

    let storyboard = storyboard(studio, id).await;
    let pak_darto = reference_bytes(studio, id, character(&storyboard, "Pak Darto")).await;
    let requests = scripted.images.requests();
    for number in 1..=4 {
        assert!(
            references(still_of(&requests, number)).contains(&pak_darto),
            "Scene {number} shows Pak Darto"
        );
    }
}

#[tokio::test]
async fn a_narrator_only_story_has_no_character_references() {
    let scripted = Scripted::new();
    let harness = scripted.harness().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = start(studio, niche, IDEA).await;

    assert!(storyboard(studio, id).await.characters.is_empty());
    let requests = scripted.images.requests();
    assert_eq!(requests.len(), 4, "four stills, no reference");
    assert!(requests.iter().all(|request| request.references.is_empty()));
}

#[tokio::test]
async fn regenerating_a_new_characters_reference_redraws_the_stills_it_is_in() {
    let scripted = Scripted::new();
    let harness = scripted.harness().await;
    let studio = &harness.studio;
    let (niche, _) = niche_with_mbah_sarmi(studio).await;
    dialogue(&scripted.writer);
    let id = start(studio, niche, IDEA).await;
    let before = storyboard(studio, id).await;
    let penumpang = character(&before, "Penumpang").clone();
    let scene_3 = before.scenes[2].still.clone();

    studio
        .regenerate_new_character_reference(id, new_id(&penumpang))
        .await
        .unwrap();

    let regenerating = storyboard(studio, id).await;
    assert!(character(&regenerating, "Penumpang").regenerating);
    assert!(matches!(
        studio.approve_storyboard(id).await,
        Err(StoryboardGateError::Regenerating)
    ));
    assert!(matches!(
        studio
            .regenerate_new_character_reference(id, new_id(&penumpang))
            .await,
        Err(StoryboardGateError::Regenerating)
    ));

    studio.work_until_idle().await.unwrap();

    let after = storyboard(studio, id).await;
    let new_penumpang = character(&after, "Penumpang");
    assert!(!new_penumpang.regenerating);
    assert_ne!(new_penumpang.reference, penumpang.reference);
    let image = reference_bytes(studio, id, new_penumpang).await;
    // Scene 3 (Penumpang speaks) is redrawn from the new reference; the
    // others keep their stills.
    assert_ne!(after.scenes[2].still, scene_3);
    assert!(!after.scenes[2].regenerating);
    assert_eq!(
        references(still_of(&scripted.images.requests(), 3)),
        [image]
    );
    for index in [0, 1, 3] {
        assert_eq!(after.scenes[index].still, before.scenes[index].still);
    }
    let entries = studio.production_spending(id).await.unwrap();
    assert_eq!(reference_charges(&entries).len(), 3, "two, then one again");
    studio.approve_storyboard(id).await.unwrap();
}

#[tokio::test]
async fn only_a_character_of_the_production_waiting_at_the_gate_can_be_regenerated() {
    let scripted = Scripted::new();
    let harness = scripted.harness().await;
    let studio = &harness.studio;
    let (niche, _) = niche_with_mbah_sarmi(studio).await;
    dialogue(&scripted.writer);
    let id = start(studio, niche, IDEA).await;
    let penumpang = new_id(character(&storyboard(studio, id).await, "Penumpang"));

    assert!(matches!(
        studio
            .regenerate_new_character_reference(id, NewCharacterId::from(i64::MAX))
            .await,
        Err(StoryboardGateError::CharacterNotFound)
    ));
    studio.approve_storyboard(id).await.unwrap();
    assert!(matches!(
        studio
            .regenerate_new_character_reference(id, penumpang)
            .await,
        Err(StoryboardGateError::NotAtGate)
    ));
}
