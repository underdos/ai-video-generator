//! The Cast of a Production's Story (US 46, 52, 53): the Narrator, the
//! Niche's Recurring Characters, and new Characters the writer invented,
//! each with the voice that speaks its Lines.
//!
//! Lines name their speaker (`lines.character`, `None` for the Narrator).
//! A name that matches one of the Niche's Recurring Characters
//! (case-insensitively) is that Recurring Character and always speaks with
//! its Niche voice, looked up when needed. Any other name is a new
//! Character: it gets a voice of its own, distinct from the Narrator's, the
//! Recurring Characters', and the other new Characters', kept in
//! `production_characters` for the rest of the Production.

use providers::speech::ElevenLabsSpeech;
use providers::voices::{VoiceId, VoiceProvider};
use sqlx::{PgConnection, Row};

use crate::{CharacterId, CharacterVoice, Error, Niche, ProductionId, Studio};

/// Who a Cast member is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastRole {
    Narrator,
    /// One of the Niche's Recurring Characters.
    Recurring(CharacterId),
    /// A Character new to this Story.
    New,
}

/// One speaker of a Story and the voice that speaks its Lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastMember {
    pub role: CastRole,
    /// The Character's name; `None` for the Narrator.
    pub name: Option<String>,
    /// `None` for a Narrator without a chosen voice (the speech provider's
    /// default speaks), or a new Character not given a voice yet.
    pub voice: Option<CharacterVoice>,
}

/// Voices for new Characters when the Operator's ElevenLabs voices cannot
/// be listed (Dry Runs, no key, listing failed): ElevenLabs' default voices
/// (their ElevenLabs ids), which every account has and which speak every
/// language the multilingual model does.
pub const CHARACTER_VOICES: &[(&str, &str)] = &[
    ("EXAVITQu4vr4xnSDxMaL", "Sarah"),
    ("TX3LPaxmHKxFdv7VOQHJ", "Liam"),
    ("XrExE9yKIg1WjnnlVkGX", "Matilda"),
    ("nPczCjzI2devNBz1zQrb", "Brian"),
    ("cgSgspJ2msm6clMCkdW9", "Jessica"),
    ("CwhRBWXzGAHq8TQ4Fs17", "Roger"),
    ("FGY2WhTYpPnrIDTdsKH5", "Laura"),
    ("IKne3meq5aSn9XLyUdCD", "Charlie"),
    ("pFZP5JQG7iQjIQuC4Bku", "Lily"),
    ("N2lVS1w4EtoT3dr4eOWO", "Callum"),
    ("Xb7hH8MSUJpSbSDYk0k2", "Alice"),
    ("cjVigY5qzO86Huf0OWal", "Eric"),
    ("XB0fDUnXU5powFXDhCwa", "Charlotte"),
    ("onwK4e9ZLuTAKqWW03F9", "Daniel"),
    ("SAz9YHcvj6GT2YYXdXww", "River"),
    ("iP95p4xoKVk53GoZ742B", "Chris"),
    ("9BWtsMINqrJLrRacOk9x", "Aria"),
    ("bIHbv24MWmeRgasZH58o", "Will"),
    ("pqHfZKP75CvOlQylNhV4", "Bill"),
];

/// Voices for new Characters of a Niche narrated by Azure when Azure's
/// voices cannot be listed: its standard neural voices for the language
/// (`(voice name, name)`).
pub const AZURE_CHARACTER_VOICES: &[(&str, &str)] = &[
    ("id-ID-GadisNeural", "Gadis"),
    ("id-ID-ArdiNeural", "Ardi"),
    ("en-US-JennyNeural", "Jenny"),
    ("en-US-GuyNeural", "Guy"),
    ("en-US-AriaNeural", "Aria"),
    ("en-US-DavisNeural", "Davis"),
    ("en-US-AvaNeural", "Ava"),
    ("en-US-AndrewNeural", "Andrew"),
    ("en-US-EmmaNeural", "Emma"),
    ("en-US-BrianNeural", "Brian"),
];

/// The built-in voices of `provider` that speak `language`, with their
/// stored ids.
fn built_in_voices(provider: VoiceProvider, language: &str) -> Vec<CharacterVoice> {
    match provider {
        VoiceProvider::Azure => {
            let locale = providers::voices::azure_locale(language).unwrap_or("id-ID");
            AZURE_CHARACTER_VOICES
                .iter()
                .filter(|(id, _)| id.starts_with(locale))
                .map(|(id, name)| CharacterVoice {
                    id: VoiceId::azure(*id).to_string(),
                    name: (*name).to_owned(),
                })
                .collect()
        }
        _ => CHARACTER_VOICES
            .iter()
            .map(|(id, name)| CharacterVoice {
                id: VoiceId::elevenlabs(*id).to_string(),
                name: (*name).to_owned(),
            })
            .collect(),
    }
}

/// The provider new Characters' voices come from: the Narrator's, or
/// ElevenLabs when the Narrator has no voice (the default) or is the
/// Operator's own (which is never given to a Character).
pub(crate) fn narrator_provider(niche: &Niche) -> VoiceProvider {
    match niche
        .style
        .narrator_voice
        .as_ref()
        .and_then(|voice| VoiceId::parse(&voice.id))
        .map(|voice| voice.provider())
    {
        Some(VoiceProvider::Azure) => VoiceProvider::Azure,
        _ => VoiceProvider::ElevenLabs,
    }
}

/// How speaker names compare: trimmed, case-insensitive.
pub(crate) fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The Cast of the Story of `production`, in this order: Recurring
/// Characters, new Characters (each group by first Line), then the Narrator.
/// Only speakers with at least one Line are in it.
pub(crate) async fn cast(
    conn: &mut PgConnection,
    production: ProductionId,
    niche: &Niche,
) -> Result<Vec<CastMember>, sqlx::Error> {
    let speakers: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT l.character FROM lines l JOIN scenes s ON s.id = l.scene_id \
         WHERE s.production_id = $1 ORDER BY s.position, l.position",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    let recurring = sqlx::query(
        "SELECT id, name, voice_id, voice_name FROM recurring_characters WHERE niche_id = $1",
    )
    .bind(niche.id.get())
    .fetch_all(&mut *conn)
    .await?;
    let new = sqlx::query(
        "SELECT name, voice_id, voice_name FROM production_characters WHERE production_id = $1",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;

    let mut narrator = false;
    let mut recurring_cast = Vec::new();
    let mut new_cast = Vec::new();
    let mut seen = Vec::new();
    for speaker in &speakers {
        let Some(name) = speaker.as_deref().filter(|name| !name.trim().is_empty()) else {
            narrator = true;
            continue;
        };
        if seen.contains(&key(name)) {
            continue;
        }
        seen.push(key(name));
        let voice_of =
            |row: &sqlx::postgres::PgRow| -> Result<Option<CharacterVoice>, sqlx::Error> {
                let id: Option<String> = row.try_get("voice_id")?;
                let name: Option<String> = row.try_get("voice_name")?;
                Ok(id.filter(|id| !id.is_empty()).map(|id| CharacterVoice {
                    id,
                    name: name.unwrap_or_default(),
                }))
            };
        let matches = |row: &&sqlx::postgres::PgRow| {
            row.try_get::<String, _>("name")
                .is_ok_and(|other| key(&other) == key(name))
        };
        if let Some(row) = recurring.iter().find(matches) {
            recurring_cast.push(CastMember {
                role: CastRole::Recurring(CharacterId::from(row.try_get::<i64, _>("id")?)),
                name: Some(row.try_get("name")?),
                voice: voice_of(row)?,
            });
        } else {
            new_cast.push(CastMember {
                role: CastRole::New,
                name: Some(name.trim().to_owned()),
                voice: new
                    .iter()
                    .find(matches)
                    .map(voice_of)
                    .transpose()?
                    .flatten(),
            });
        }
    }
    let narrator = narrator.then(|| CastMember {
        role: CastRole::Narrator,
        name: None,
        voice: niche
            .style
            .narrator_voice
            .as_ref()
            .map(|voice| CharacterVoice {
                id: voice.id.clone(),
                name: voice.name.clone(),
            }),
    });
    Ok(recurring_cast
        .into_iter()
        .chain(new_cast)
        .chain(narrator)
        .collect())
}

/// The voice id that speaks a Line of `speaker` (`None` for the Narrator)
/// in `cast`; empty means the speech provider's default voice.
pub(crate) fn voice_for(cast: &[CastMember], speaker: Option<&str>) -> Option<String> {
    let speaker = speaker.filter(|name| !name.trim().is_empty());
    let member = cast.iter().find(|member| match (speaker, &member.name) {
        (None, None) => true,
        (Some(name), Some(other)) => key(name) == key(other),
        _ => false,
    })?;
    match (&member.voice, member.role) {
        (Some(voice), _) => Some(voice.id.clone()),
        (None, CastRole::Narrator) => Some(String::new()),
        (None, _) => None,
    }
}

/// The voice that speaks a Line of `character` in `cast`, with its
/// provider; no voice is ElevenLabs' default voice. `None` when the
/// Character has no voice yet or an unknown one.
pub(crate) fn line_voice(cast: &[CastMember], character: Option<&str>) -> Option<VoiceId> {
    match voice_for(cast, character)?.as_str() {
        "" => Some(VoiceId::elevenlabs("")),
        id => VoiceId::parse(id),
    }
}

/// Gives every new Character of the Story of `production` that has no voice
/// yet a voice of its own, from the Narrator's provider (US 12;
/// [`narrator_provider`]). Candidates are that provider's voices for the
/// Niche's language (except in a Dry Run), else its built-in voices
/// ([`CHARACTER_VOICES`], [`AZURE_CHARACTER_VOICES`]). Voices already
/// taken by the Narrator, the Niche's Recurring Characters, or another new
/// Character are skipped while any other is left.
pub(crate) async fn cast_new_characters(
    studio: &Studio,
    production: ProductionId,
    niche: &Niche,
    dry_run: bool,
) -> Result<(), Error> {
    let mut conn = studio.pool.acquire().await?;
    let unvoiced: Vec<String> = cast(&mut conn, production, niche)
        .await?
        .into_iter()
        .filter(|member| member.role == CastRole::New && member.voice.is_none())
        .filter_map(|member| member.name)
        .collect();
    if unvoiced.is_empty() {
        return Ok(());
    }
    drop(conn);

    let provider = narrator_provider(niche);
    let listed = if dry_run {
        Vec::new()
    } else {
        studio
            .provider_voices(provider, niche.settings.language)
            .await
            .unwrap_or_default()
    };
    let candidates: Vec<CharacterVoice> = if listed.is_empty() {
        built_in_voices(provider, niche.settings.language.code())
    } else {
        listed
            .into_iter()
            .map(|voice| CharacterVoice {
                id: voice.id,
                name: voice.name,
            })
            .collect()
    };

    let mut conn = studio.pool.acquire().await?;
    let mut taken: Vec<String> = sqlx::query_scalar(
        "SELECT voice_id FROM recurring_characters WHERE niche_id = $1 AND voice_id IS NOT NULL \
         UNION SELECT voice_id FROM production_characters WHERE production_id = $2",
    )
    .bind(niche.id.get())
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    taken.push(niche.style.narrator_voice.as_ref().map_or_else(
        || VoiceId::elevenlabs(ElevenLabsSpeech::DEFAULT_VOICE).to_string(),
        |voice| voice.id.clone(),
    ));
    let now = studio.clock.now();
    for (index, name) in unvoiced.iter().enumerate() {
        let voice = candidates
            .iter()
            .find(|voice| !taken.contains(&voice.id))
            // More Characters than voices: share one rather than none.
            .unwrap_or(&candidates[index % candidates.len()])
            .clone();
        sqlx::query(
            "INSERT INTO production_characters (production_id, name, voice_id, voice_name, \
             created_at) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(production.get())
        .bind(name)
        .bind(&voice.id)
        .bind(&voice.name)
        .bind(now)
        .execute(&mut *conn)
        .await?;
        taken.push(voice.id);
    }
    Ok(())
}
