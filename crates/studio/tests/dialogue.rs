//! Seam 1: multi-voice dialogue Stories (spec #1, US 46, 52, 53). The
//! writer attributes each Line to the Narrator or a named Character; the
//! Story Gate shows the Cast; new Characters get distinct voices while
//! Recurring Characters always speak with their Niche voice; and the
//! duration fit still holds with several voices.

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use common::{short_niche, studio_with, work_through_gates};
use providers::Providers;
use providers::keys::StandInKeyValidator;
use providers::stand_in::{StandInSpeech, StandInWriter};
use providers::voices::{StandInVoiceCatalog, Voice};
use studio::{
    CastMember, CastRole, CharacterSettings, CharacterVoice, MasterKey, NarratorVoice, NicheId,
    ProductionId, ProductionStatus, Provider, StartProduction, Step, Studio,
};

const IDEA: &str = "Bus hantu jurusan Bekasi: penumpang terakhir yang membayar dengan uang lama.";
const NARRATOR: &str = "elevenlabs:voice-arya";
const MBAH_SARMI_VOICE: &str = "elevenlabs:voice-ratna";

/// Real (not Dry Run) providers: stand-ins the test can script and inspect.
struct Scripted {
    writer: StandInWriter,
    speech: StandInSpeech,
}

impl Scripted {
    fn new() -> Self {
        Self {
            writer: StandInWriter::new(),
            speech: StandInSpeech::new(),
        }
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            speech: Arc::new(self.speech.clone()),
            ..Providers::stand_ins()
        }
    }
}

fn voice(id: &str, name: &str) -> CharacterVoice {
    CharacterVoice {
        id: id.into(),
        name: name.into(),
    }
}

/// A 15 s Niche with a Narrator voice and the Recurring Character Mbah
/// Sarmi.
async fn niche_with_mbah_sarmi(studio: &Studio) -> NicheId {
    let niche = short_niche(studio).await;
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(NarratorVoice {
        id: NARRATOR.into(),
        name: "Arya".into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
    studio
        .create_recurring_character(
            niche,
            CharacterSettings {
                name: "Mbah Sarmi".into(),
                look: "Nenek Jawa 70-an, rambut putih disanggul, kebaya cokelat pudar.".into(),
                role: "Membuka setiap cerita dengan bisikan.".into(),
                voice: Some(voice(MBAH_SARMI_VOICE, "Ratna")),
            },
        )
        .await
        .unwrap();
    niche
}

/// The stand-in writer's 15 s Story has four Lines, one per Scene: the
/// Narrator, Mbah Sarmi, and two new Characters.
fn dialogue(writer: &StandInWriter) {
    writer.set_speakers(vec![
        None,
        Some("Mbah Sarmi".into()),
        Some("Penumpang".into()),
        Some("Pak Darto".into()),
    ]);
}

async fn start(studio: &Studio, niche: NicheId) -> ProductionId {
    studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap()
}

async fn work_to_story_gate(studio: &Studio, id: ProductionId) {
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story),
        "{production:?}"
    );
}

async fn cast(studio: &Studio, id: ProductionId) -> Vec<CastMember> {
    studio
        .story_review(id)
        .await
        .unwrap()
        .expect("a Story at the gate")
        .cast
}

fn member<'a>(cast: &'a [CastMember], name: &str) -> &'a CastMember {
    cast.iter()
        .find(|member| member.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name} is in the Cast: {cast:?}"))
}

fn voice_id(member: &CastMember) -> String {
    member.voice.as_ref().expect("a voice").id.clone()
}

/// The voice each Line was spoken with (as stored, with its provider), by
/// the Line's speaker (`None` for the Narrator), in Story order.
async fn spoken_by(
    studio: &Studio,
    id: ProductionId,
    speech: &StandInSpeech,
) -> Vec<(Option<String>, String)> {
    let voicing = studio.production_voicing(id).await.unwrap().unwrap();
    let voice_of: HashMap<String, String> = speech
        .spoken()
        .into_iter()
        .map(|request| (request.text, format!("elevenlabs:{}", request.voice)))
        .collect();
    voicing
        .scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| {
            let voice = voice_of.get(&line.text).cloned().unwrap_or_else(|| {
                panic!("the Line {line:?} was voiced");
            });
            (line.character.clone(), voice)
        })
        .collect()
}

#[tokio::test]
async fn the_writer_is_offered_the_niches_recurring_characters() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = niche_with_mbah_sarmi(studio).await;

    let id = start(studio, niche).await;
    work_to_story_gate(studio, id).await;

    let briefs = scripted.writer.story_briefs();
    assert_eq!(briefs.len(), 1);
    let offered = &briefs[0].characters;
    assert_eq!(offered.len(), 1, "{offered:?}");
    assert_eq!(offered[0].name, "Mbah Sarmi");
    assert!(offered[0].look.contains("kebaya"), "{offered:?}");
    assert!(offered[0].role.contains("bisikan"), "{offered:?}");
}

#[tokio::test]
async fn each_line_is_attributed_to_the_narrator_or_a_named_character() {
    let scripted = Scripted::new();
    dialogue(&scripted.writer);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = niche_with_mbah_sarmi(studio).await;

    let id = start(studio, niche).await;
    work_to_story_gate(studio, id).await;

    let review = studio.story_review(id).await.unwrap().unwrap();
    let speakers: Vec<Option<&str>> = review
        .scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| line.character.as_deref())
        .collect();
    assert_eq!(
        speakers,
        [
            None,
            Some("Mbah Sarmi"),
            Some("Penumpang"),
            Some("Pak Darto")
        ]
    );
}

#[tokio::test]
async fn the_story_gate_shows_the_cast_recurring_and_new_with_distinct_voices() {
    let scripted = Scripted::new();
    dialogue(&scripted.writer);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = niche_with_mbah_sarmi(studio).await;

    let id = start(studio, niche).await;
    work_to_story_gate(studio, id).await;

    let cast = cast(studio, id).await;
    assert_eq!(cast.len(), 4, "{cast:?}");
    let mbah_sarmi = member(&cast, "Mbah Sarmi");
    assert!(
        matches!(mbah_sarmi.role, CastRole::Recurring(_)),
        "{cast:?}"
    );
    assert_eq!(mbah_sarmi.voice, Some(voice(MBAH_SARMI_VOICE, "Ratna")));
    for new in ["Penumpang", "Pak Darto"] {
        assert_eq!(member(&cast, new).role, CastRole::New, "{cast:?}");
    }
    let narrator = cast
        .iter()
        .find(|member| member.role == CastRole::Narrator)
        .expect("the Narrator is in the Cast");
    assert_eq!(narrator.name, None);
    assert_eq!(narrator.voice, Some(voice(NARRATOR, "Arya")));

    let mut voices: Vec<String> = cast.iter().map(voice_id).collect();
    voices.sort();
    voices.dedup();
    assert_eq!(
        voices.len(),
        4,
        "every speaker has a voice of its own: {cast:?}"
    );
}

#[tokio::test]
async fn a_narrator_only_story_has_only_the_narrator_in_its_cast() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = start(studio, niche).await;
    work_to_story_gate(studio, id).await;

    let cast = cast(studio, id).await;
    assert_eq!(
        cast,
        [CastMember {
            role: CastRole::Narrator,
            name: None,
            voice: None,
        }],
        "no Narrator voice set: the provider default speaks"
    );
}

#[tokio::test]
async fn new_characters_keep_their_voices_through_a_revision() {
    let scripted = Scripted::new();
    dialogue(&scripted.writer);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = niche_with_mbah_sarmi(studio).await;
    let id = start(studio, niche).await;
    work_to_story_gate(studio, id).await;
    let before = voice_id(member(&cast(studio, id).await, "Penumpang"));

    studio
        .request_story_revision(id, "Hook-nya kurang nendang.")
        .await
        .unwrap();
    work_to_story_gate(studio, id).await;

    let after = voice_id(member(&cast(studio, id).await, "Penumpang"));
    assert_eq!(after, before);
}

#[tokio::test]
async fn every_line_is_voiced_by_its_speakers_voice_and_recurring_characters_by_their_niche_voice()
{
    let scripted = Scripted::new();
    dialogue(&scripted.writer);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = niche_with_mbah_sarmi(studio).await;
    let id = start(studio, niche).await;
    work_to_story_gate(studio, id).await;
    let cast = cast(studio, id).await;
    // The Operator gives Mbah Sarmi another voice before approving.
    let mbah_sarmi = studio.recurring_characters(niche).await.unwrap()[0].clone();
    studio
        .edit_recurring_character(
            mbah_sarmi.id,
            CharacterSettings {
                name: mbah_sarmi.name.clone(),
                look: mbah_sarmi.look.clone(),
                role: mbah_sarmi.role.clone(),
                voice: Some(voice("elevenlabs:voice-lastri", "Lastri")),
            },
        )
        .await
        .unwrap();

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let spoken = spoken_by(studio, id, &scripted.speech).await;
    let expected = vec![
        (None, NARRATOR.to_owned()),
        (
            Some("Mbah Sarmi".to_owned()),
            "elevenlabs:voice-lastri".to_owned(),
        ),
        (
            Some("Penumpang".to_owned()),
            voice_id(member(&cast, "Penumpang")),
        ),
        (
            Some("Pak Darto".to_owned()),
            voice_id(member(&cast, "Pak Darto")),
        ),
    ];
    assert_eq!(spoken, expected);
}

#[tokio::test]
async fn the_duration_fit_still_holds_with_several_voices() {
    let scripted = Scripted::new();
    dialogue(&scripted.writer);
    // Slower than the Word Budget assumes: the Story must be trimmed.
    scripted.speech.set_ms_per_word(560);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = niche_with_mbah_sarmi(studio).await;
    let id = start(studio, niche).await;
    work_to_story_gate(studio, id).await;
    let cast = cast(studio, id).await;

    work_through_gates(studio, id).await;

    let voicing = studio.production_voicing(id).await.unwrap().unwrap();
    assert!(voicing.fits >= 1, "{voicing:?}");
    let actual = f64::from(voicing.duration_ms.expect("voiced"));
    let target = f64::from(voicing.target_ms);
    assert!(
        (actual - target).abs() <= target * 0.1,
        "voiced {actual} ms for {target} ms"
    );
    // Re-voiced Lines kept their speakers and their voices.
    let spoken = spoken_by(studio, id, &scripted.speech).await;
    let speakers: Vec<Option<&str>> = spoken.iter().map(|(who, _)| who.as_deref()).collect();
    assert_eq!(
        speakers,
        [
            None,
            Some("Mbah Sarmi"),
            Some("Penumpang"),
            Some("Pak Darto")
        ]
    );
    assert_eq!(spoken[0].1, NARRATOR);
    assert_eq!(spoken[1].1, MBAH_SARMI_VOICE);
    assert_eq!(spoken[2].1, voice_id(member(&cast, "Penumpang")));
    assert_eq!(spoken[3].1, voice_id(member(&cast, "Pak Darto")));
}

#[tokio::test]
async fn new_characters_get_voices_that_speak_the_niches_language() {
    let scripted = Scripted::new();
    dialogue(&scripted.writer);
    let harness = studio_with(scripted.providers()).await;
    let catalog = StandInVoiceCatalog::new();
    let catalog_voice = |id: &str, name: &str| Voice {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        preview_url: None,
    };
    // The Narrator's and Mbah Sarmi's voices are listed too; they are taken.
    catalog.set_voices(
        "id",
        vec![
            catalog_voice(NARRATOR, "Arya"),
            catalog_voice(MBAH_SARMI_VOICE, "Ratna"),
            catalog_voice("elevenlabs:voice-sari", "Sari"),
            catalog_voice("elevenlabs:voice-joko", "Joko"),
        ],
    );
    let studio = harness
        .studio
        .clone()
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new())
        .with_voice_catalog(catalog);
    studio
        .save_api_key(Provider::ElevenLabs, "sk_5e1f0c9a8b7d6e5f4a3b2c1d0e9f8a7b")
        .await
        .unwrap();
    let niche = niche_with_mbah_sarmi(&studio).await;

    let id = start(&studio, niche).await;
    work_to_story_gate(&studio, id).await;

    let cast = cast(&studio, id).await;
    assert_eq!(
        member(&cast, "Penumpang").voice,
        Some(voice("elevenlabs:voice-sari", "Sari"))
    );
    assert_eq!(
        member(&cast, "Pak Darto").voice,
        Some(voice("elevenlabs:voice-joko", "Joko"))
    );
}
