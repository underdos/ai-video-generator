//! Seam 1: voices chosen together with their provider (spec #41, US 11–14).
//! Stored voice ids carry their provider (`elevenlabs:<id>`,
//! `azure:<name>`), the migration qualifies every voice stored before,
//! pickers get each provider's voices grouped (a provider without a key is
//! unavailable), a Production narrated by an Azure voice is voiced by Azure
//! at $0, new Characters get voices of the Narrator's provider, and an
//! Azure quota refusal fails the voicing with a message that names it.

mod common;

use std::sync::Arc;

use common::{short_niche, studio_with, work_through_gates};
use db::testing::TestDb;
use providers::keys::StandInKeyValidator;
use providers::stand_in::{StandInSpeech, StandInWriter};
use providers::voices::{StandInVoiceCatalog, Voice};
use providers::{ProviderError, Providers};
use studio::{
    Capability, CharacterSettings, CharacterVoice, Cost, Language, MasterKey, NarratorVoice,
    NicheId, NicheSettings, ProductionId, ProductionStatus, Provider, ProviderConcurrency,
    StartProduction, Studio, VoiceGroup, VoiceGroupState, VoiceProvider,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";
const GADIS: &str = "azure:id-ID-GadisNeural";

/// Real (not Dry Run) providers: an ElevenLabs and an Azure stand-in the
/// test can tell apart, and a writer it can script.
struct Scripted {
    writer: StandInWriter,
    elevenlabs: StandInSpeech,
    azure: StandInSpeech,
}

impl Scripted {
    fn new() -> Self {
        let elevenlabs = StandInSpeech::new();
        elevenlabs.script().charge(Cost::from_cents(1));
        Self {
            writer: StandInWriter::new(),
            elevenlabs,
            azure: StandInSpeech::azure(),
        }
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            speech: Arc::new(self.elevenlabs.clone()),
            azure_speech: Arc::new(self.azure.clone()),
            ..Providers::stand_ins()
        }
    }
}

async fn narrated_by(studio: &Studio, niche: NicheId, id: &str, name: &str) {
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(NarratorVoice {
        id: id.into(),
        name: name.into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
}

async fn produce(studio: &Studio, niche: NicheId) -> ProductionId {
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            narrator_voice: None,
            dry_run: false,
        })
        .await
        .unwrap();
    work_through_gates(studio, id).await;
    id
}

#[tokio::test]
async fn a_production_narrated_by_an_azure_voice_is_voiced_by_azure_at_no_cost() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    narrated_by(studio, niche, GADIS, "Gadis").await;

    let id = produce(studio, niche).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(scripted.elevenlabs.spoken().is_empty());
    let spoken = scripted.azure.spoken();
    assert!(!spoken.is_empty());
    assert!(
        spoken
            .iter()
            .all(|request| request.voice == "id-ID-GadisNeural"),
        "Azure gets its own voice name: {spoken:?}"
    );
    // Scene durations and Captions work from Azure's word timings as they
    // do from ElevenLabs'.
    let voicing = studio.production_voicing(id).await.unwrap().unwrap();
    assert_eq!(voicing.voiced_lines, voicing.lines);
    for line in voicing.scenes.iter().flat_map(|scene| &scene.lines) {
        assert_eq!(line.words.len(), line.text.split_whitespace().count());
    }
    assert!(
        voicing
            .scenes
            .iter()
            .all(|scene| scene.duration_ms.is_some_and(|ms| ms > 0))
    );
    let speech: Vec<_> = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Speech)
        .collect();
    assert_eq!(speech.len(), spoken.len(), "one entry per voiced Line");
    assert!(speech.iter().all(|entry| {
        entry.charge.provider == Provider::AzureSpeech && entry.charge.cost == Cost::ZERO
    }));
}

#[tokio::test]
async fn an_azure_quota_refusal_fails_the_voicing_with_a_message_that_names_the_quota() {
    let scripted = Scripted::new();
    scripted.azure.script().fail_next(
        1,
        ProviderError::fatal(
            "Azure Speech refused the Line (403): Azure Speech's free quota (F0: 500,000 \
             characters a month, 20 requests a minute) is used up or was exceeded",
        ),
    );
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    narrated_by(studio, niche, GADIS, "Gadis").await;

    let id = produce(studio, niche).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        production.status,
        ProductionStatus::Failed,
        "{production:?}"
    );
    let error = production.error.unwrap_or_default();
    assert!(error.contains("free quota"), "{error}");
}

#[tokio::test]
async fn new_characters_get_voices_from_the_narrators_provider() {
    let scripted = Scripted::new();
    scripted
        .writer
        .set_speakers(vec![None, Some("Pak Darto".into())]);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    narrated_by(studio, niche, GADIS, "Gadis").await;

    let id = produce(studio, niche).await;

    let review = studio.story_review(id).await.unwrap().expect("a Story");
    let darto = review
        .cast
        .iter()
        .find(|member| member.name.as_deref() == Some("Pak Darto"))
        .expect("Pak Darto speaks");
    // Azure's other Indonesian voice: the Narrator already speaks with Gadis.
    assert_eq!(
        darto.voice.as_ref().map(|voice| voice.id.as_str()),
        Some("azure:id-ID-ArdiNeural")
    );
    assert!(scripted.elevenlabs.spoken().is_empty());
    assert!(
        scripted
            .azure
            .spoken()
            .iter()
            .any(|request| request.voice == "id-ID-ArdiNeural")
    );
}

#[tokio::test]
async fn stored_voices_carry_their_provider() {
    let harness = studio_with(Providers::stand_ins()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    // A bare id, as the pickers sent before providers, is an ElevenLabs voice.
    narrated_by(studio, niche, "JBFqnCBsd6RMkjVDRZzb", "George").await;
    let character = studio
        .create_recurring_character(
            niche,
            CharacterSettings {
                name: "Mbah Sarmi".into(),
                look: "Nenek Jawa 70-an, kebaya cokelat pudar.".into(),
                role: String::new(),
                voice: Some(CharacterVoice {
                    id: "azure:id-ID-ArdiNeural".into(),
                    name: "Ardi".into(),
                }),
            },
        )
        .await
        .unwrap();

    let style = studio.niche(niche).await.unwrap().unwrap().style;
    assert_eq!(
        style.narrator_voice.map(|voice| voice.id),
        Some("elevenlabs:JBFqnCBsd6RMkjVDRZzb".into())
    );
    assert_eq!(
        studio
            .recurring_character(character)
            .await
            .unwrap()
            .and_then(|character| character.voice)
            .map(|voice| voice.id),
        Some("azure:id-ID-ArdiNeural".into())
    );
}

#[tokio::test]
async fn pickers_get_each_providers_voices_and_a_provider_without_a_key_is_unavailable() {
    let harness = studio_with(Providers::stand_ins()).await;
    let elevenlabs = StandInVoiceCatalog::new();
    let george = Voice {
        id: "elevenlabs:JBFqnCBsd6RMkjVDRZzb".into(),
        name: "George".into(),
        description: "warm, middle aged, male".into(),
        preview_url: Some("https://example.com/george.mp3".into()),
    };
    elevenlabs.set_voices("id", vec![george.clone()]);
    let azure = StandInVoiceCatalog::new();
    let gadis = Voice {
        id: GADIS.into(),
        name: "Gadis".into(),
        description: "id-ID · perempuan".into(),
        preview_url: None,
    };
    azure.set_voices("id", vec![gadis.clone()]);
    let studio = harness
        .studio
        .clone()
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new())
        .with_voice_catalog(elevenlabs)
        .with_azure_voice_catalog(azure);
    studio
        .save_api_key(Provider::ElevenLabs, "sk_3f9a1c0d2e4b5a6978c1d2e3f4a5")
        .await
        .unwrap();

    let groups = studio.voice_choices(Language::Indonesian).await.unwrap();

    assert_eq!(
        groups,
        vec![
            VoiceGroup {
                provider: VoiceProvider::ElevenLabs,
                state: VoiceGroupState::Listed(vec![george.clone()]),
            },
            VoiceGroup {
                provider: VoiceProvider::Azure,
                state: VoiceGroupState::NoApiKey,
            },
        ]
    );

    studio
        .save_api_key_in_region(
            Provider::AzureSpeech,
            "4f1c0d2e3b5a69788c1d2e3f4a5b6c7d",
            Some("southeastasia"),
        )
        .await
        .unwrap();
    let groups = studio.voice_choices(Language::Indonesian).await.unwrap();
    assert_eq!(groups[1].state, VoiceGroupState::Listed(vec![gadis]));
}

#[test]
fn azure_calls_have_a_concurrency_slot_of_their_own() {
    assert_eq!(
        ProviderConcurrency::default().limit(Provider::AzureSpeech),
        Some(1)
    );
}

#[tokio::test]
async fn the_voice_id_migration_qualifies_every_voice_stored_before_as_elevenlabs() {
    let (_db, pool) = TestDb::migrated_before("provider qualified voices").await;
    let studio = Studio::new(pool.clone());
    let niche = studio
        .create_niche(NicheSettings {
            name: "Horor Urban Legend".into(),
            content_direction: "Kisah horor dan urban legend Indonesia.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    let other = studio
        .create_niche(NicheSettings {
            name: "Sains Santai".into(),
            content_direction: "Sains sehari-hari yang dijelaskan santai.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    // Rows as the earlier schema stored them: bare ElevenLabs ids.
    sqlx::query(
        "UPDATE niches SET narrator_voice_id = 'JBFqnCBsd6RMkjVDRZzb', \
         narrator_voice_name = 'George' WHERE id = $1",
    )
    .bind(niche.get())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO recurring_characters (niche_id, name, look, voice_id, voice_name, \
         created_at, updated_at) VALUES ($1, 'Mbah Sarmi', 'Nenek', 'voice-ratna', 'Ratna', \
         now(), now())",
    )
    .bind(niche.get())
    .execute(&pool)
    .await
    .unwrap();
    let production = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            narrator_voice: None,
            dry_run: true,
        })
        .await
        .unwrap()
        .get();
    sqlx::query(
        "UPDATE productions SET narrator_voice_id = 'pNInz6obpgDQGcFmaJgB', \
         narrator_voice_name = 'Sari' WHERE id = $1",
    )
    .bind(production)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO production_characters (production_id, name, voice_id, voice_name, \
         created_at) VALUES ($1, 'Pak Darto', 'TX3LPaxmHKxFdv7VOQHJ', 'Liam', now())",
    )
    .bind(production)
    .execute(&pool)
    .await
    .unwrap();
    db::migrate(&pool).await.unwrap();

    let narrator: Option<String> =
        sqlx::query_scalar("SELECT narrator_voice_id FROM niches WHERE id = $1")
            .bind(niche.get())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(narrator.as_deref(), Some("elevenlabs:JBFqnCBsd6RMkjVDRZzb"));
    let unset: Option<String> =
        sqlx::query_scalar("SELECT narrator_voice_id FROM niches WHERE id = $1")
            .bind(other.get())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(unset, None, "no voice stays no voice");
    let recurring: String = sqlx::query_scalar("SELECT voice_id FROM recurring_characters")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(recurring, "elevenlabs:voice-ratna");
    let override_voice: Option<String> =
        sqlx::query_scalar("SELECT narrator_voice_id FROM productions WHERE id = $1")
            .bind(production)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        override_voice.as_deref(),
        Some("elevenlabs:pNInz6obpgDQGcFmaJgB")
    );
    let character: String = sqlx::query_scalar("SELECT voice_id FROM production_characters")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(character, "elevenlabs:TX3LPaxmHKxFdv7VOQHJ");
}

#[tokio::test]
async fn an_azure_voice_previews_itself_once_and_keeps_the_sample() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;

    let sample = studio
        .voice_preview(GADIS)
        .await
        .unwrap()
        .expect("a sample");
    assert!(sample.ends_with("voice-previews/azure/id-ID-GadisNeural.mp3"));
    assert!(!tokio::fs::read(&sample).await.unwrap().is_empty());
    let again = studio.voice_preview(GADIS).await.unwrap();
    assert_eq!(again, Some(sample));
    let spoken = scripted.azure.spoken();
    assert_eq!(spoken.len(), 1, "made once: {spoken:?}");
    assert_eq!(spoken[0].voice, "id-ID-GadisNeural");
    assert!(spoken[0].text.contains("Gadis"), "{spoken:?}");

    // ElevenLabs has samples of its own; odd names are not voiced.
    for id in [
        "elevenlabs:pNInz6obpgDQGcFmaJgB",
        "azure:../etc",
        "operator",
    ] {
        assert_eq!(studio.voice_preview(id).await.unwrap(), None, "{id}");
    }
    assert_eq!(scripted.azure.spoken().len(), 1);
    assert!(scripted.elevenlabs.spoken().is_empty());
}
