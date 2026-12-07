//! Recurring Characters (spec #1, US 21, 53, 57): the Niche Editor's
//! *Characters* tab. Each Recurring Character of a Niche has a name, a look,
//! a role, and the ElevenLabs voice it always speaks with, plus a Character
//! Reference image that is generated through the image model (in the
//! background, paid to the Niche) or uploaded, and kept for reuse in every
//! video of the Niche.

use std::path::PathBuf;

use providers::Capability;
use providers::image::ImageRequest;
use queue::{Job, NewJob, Queue};
use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::pipeline::StepError;
use crate::{Error, Niche, NicheId, Studio};

/// The job kind that generates one Character Reference.
pub(crate) const CHARACTER_REFERENCE: &str = "character.reference";

/// The longest name a Recurring Character may have, in characters.
pub const MAX_CHARACTER_NAME: usize = 60;

/// The largest Character Reference image the Operator may upload.
pub const MAX_REFERENCE_UPLOAD_BYTES: usize = 10 * 1024 * 1024;

/// The size a Character Reference is generated at: a full-body portrait.
const REFERENCE_SIZE: (u32, u32) = (768, 1024);

/// The ledger step of what Character References cost.
const LEDGER_STEP: &str = "characters";

/// Identifies a Recurring Character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CharacterId(i64);

impl CharacterId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for CharacterId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// An ElevenLabs voice, as a Recurring Character keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterVoice {
    pub id: String,
    pub name: String,
}

/// What the Operator sets on a Recurring Character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSettings {
    pub name: String,
    /// How the Character looks; the Character Reference is drawn from it.
    pub look: String,
    /// Its role and traits in the Niche's Stories.
    pub role: String,
    /// The ElevenLabs voice it always speaks with.
    pub voice: Option<CharacterVoice>,
}

/// A Recurring Character of a Niche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurringCharacter {
    pub id: CharacterId,
    pub niche: NicheId,
    pub name: String,
    pub look: String,
    pub role: String,
    pub voice: Option<CharacterVoice>,
    pub reference: CharacterReference,
    pub usage: CharacterUsage,
}

/// The image that fixes a Recurring Character's appearance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterReference {
    /// The stored file's name, once one is made or uploaded. It changes
    /// with every new Character Reference.
    pub file: Option<String>,
    pub source: Option<ReferenceSource>,
    /// A new Character Reference is being generated.
    pub generating: bool,
    /// Why the latest generation failed.
    pub error: Option<String>,
}

/// Where a Character Reference came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceSource {
    Generated,
    Uploaded,
}

impl ReferenceSource {
    fn code(self) -> &'static str {
        match self {
            ReferenceSource::Generated => "generated",
            ReferenceSource::Uploaded => "uploaded",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "generated" => Some(ReferenceSource::Generated),
            "uploaded" => Some(ReferenceSource::Uploaded),
            _ => None,
        }
    }
}

/// How many of its Niche's videos a Recurring Character speaks in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterUsage {
    /// Productions of the Niche with a Line spoken by the Character.
    pub videos: u32,
    /// Every Production of the Niche.
    pub of_videos: u32,
}

/// What is wrong with a Recurring Character's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharacterProblem {
    NameMissing,
    NameTooLong {
        max: usize,
    },
    /// Another Recurring Character of the Niche has this name.
    NameTaken,
    LookMissing,
    VoiceMissing,
    /// Another Recurring Character of the Niche, `by`, speaks with this
    /// voice; each needs its own (US 52).
    VoiceTaken {
        by: String,
    },
}

/// Why a Recurring Character command was refused.
#[derive(Debug, thiserror::Error)]
pub enum CharacterError {
    #[error("the Niche does not exist")]
    NicheNotFound,
    #[error("the Recurring Character does not exist")]
    NotFound,
    #[error("the Recurring Character's settings are not valid: {0:?}")]
    Invalid(Vec<CharacterProblem>),
    #[error("a Character Reference is being generated")]
    Generating,
    #[error("the file is not a PNG, JPEG, or WebP image")]
    UnsupportedImage,
    #[error("the image is larger than {MAX_REFERENCE_UPLOAD_BYTES} bytes")]
    TooLarge,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for CharacterError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

const COLUMNS: &str = "c.id, c.niche_id, c.name, c.look, c.role, c.voice_id, c.voice_name, \
     c.reference_asset, c.reference_source, c.reference_generating, c.reference_error, \
     (SELECT COUNT(*) FROM productions p WHERE p.niche_id = c.niche_id \
       AND EXISTS (SELECT 1 FROM scenes s JOIN lines l ON l.scene_id = s.id \
         WHERE s.production_id = p.id AND lower(btrim(l.character)) = lower(c.name))) AS videos, \
     (SELECT COUNT(*) FROM productions p WHERE p.niche_id = c.niche_id) AS of_videos";

impl Studio {
    /// The Recurring Characters of `niche`, in the order they were made.
    pub async fn recurring_characters(
        &self,
        niche: NicheId,
    ) -> Result<Vec<RecurringCharacter>, Error> {
        let rows = sqlx::query(&format!(
            "SELECT {COLUMNS} FROM recurring_characters c WHERE c.niche_id = $1 ORDER BY c.id"
        ))
        .bind(niche.get())
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(character_from_row).collect()
    }

    pub async fn recurring_character(
        &self,
        id: CharacterId,
    ) -> Result<Option<RecurringCharacter>, Error> {
        let row = sqlx::query(&format!(
            "SELECT {COLUMNS} FROM recurring_characters c WHERE c.id = $1"
        ))
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(character_from_row).transpose()
    }

    /// Adds a Recurring Character to `niche`. Its Character Reference is
    /// then generated in the background.
    pub async fn create_recurring_character(
        &self,
        niche: NicheId,
        settings: CharacterSettings,
    ) -> Result<CharacterId, CharacterError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        // Locking the Niche keeps two saves from taking one name or voice.
        let exists: Option<i64> =
            sqlx::query_scalar("SELECT id FROM niches WHERE id = $1 FOR UPDATE")
                .bind(niche.get())
                .fetch_optional(&mut *tx)
                .await?;
        if exists.is_none() {
            return Err(CharacterError::NicheNotFound);
        }
        let (settings, voice) = validate(&mut tx, niche, None, settings).await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO recurring_characters (niche_id, name, look, role, voice_id, voice_name, \
             reference_generating, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, true, $7, $7) RETURNING id",
        )
        .bind(niche.get())
        .bind(&settings.name)
        .bind(&settings.look)
        .bind(&settings.role)
        .bind(&voice.id)
        .bind(&voice.name)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        Queue::enqueue(&mut tx, &reference_job(CharacterId(id), now)).await?;
        tx.commit().await?;
        tracing::info!(
            niche = niche.get(),
            character = id,
            "Recurring Character created"
        );
        Ok(CharacterId(id))
    }

    /// Changes a Recurring Character's settings. Its Character Reference
    /// stays; [`Studio::regenerate_character_reference`] makes a new one.
    pub async fn edit_recurring_character(
        &self,
        id: CharacterId,
        settings: CharacterSettings,
    ) -> Result<(), CharacterError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let niche = lock_niche_of(&mut tx, id).await?;
        let (settings, voice) = validate(&mut tx, niche, Some(id), settings).await?;
        sqlx::query(
            "UPDATE recurring_characters SET name = $2, look = $3, role = $4, voice_id = $5, \
             voice_name = $6, updated_at = $7 WHERE id = $1",
        )
        .bind(id.0)
        .bind(&settings.name)
        .bind(&settings.look)
        .bind(&settings.role)
        .bind(&voice.id)
        .bind(&voice.name)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Removes a Recurring Character and its Character Reference. Videos
    /// already made keep their Lines.
    pub async fn delete_recurring_character(&self, id: CharacterId) -> Result<(), CharacterError> {
        let row = sqlx::query(
            "DELETE FROM recurring_characters WHERE id = $1 RETURNING niche_id, reference_asset",
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(CharacterError::NotFound)?;
        let niche = NicheId::from(row.try_get::<i64, _>("niche_id")?);
        let _ = tokio::fs::remove_dir_all(self.assets.niche_path(niche, &character_dir(id))).await;
        tracing::info!(character = id.0, "Recurring Character deleted");
        Ok(())
    }

    /// Generates a new Character Reference in the background. The current
    /// one stays until the new one is stored.
    pub async fn regenerate_character_reference(
        &self,
        id: CharacterId,
    ) -> Result<(), CharacterError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let generating: bool = sqlx::query_scalar(
            "SELECT reference_generating FROM recurring_characters WHERE id = $1 FOR UPDATE",
        )
        .bind(id.0)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CharacterError::NotFound)?;
        if generating {
            return Err(CharacterError::Generating);
        }
        sqlx::query(
            "UPDATE recurring_characters SET reference_generating = true, reference_error = NULL, \
             updated_at = $2 WHERE id = $1",
        )
        .bind(id.0)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        Queue::enqueue(&mut tx, &reference_job(id, now)).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Replaces the Character Reference with an image the Operator
    /// uploaded (PNG, JPEG, or WebP). Costs nothing.
    pub async fn upload_character_reference(
        &self,
        id: CharacterId,
        bytes: &[u8],
    ) -> Result<(), CharacterError> {
        if bytes.len() > MAX_REFERENCE_UPLOAD_BYTES {
            return Err(CharacterError::TooLarge);
        }
        let extension = image_extension(bytes).ok_or(CharacterError::UnsupportedImage)?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT niche_id, reference_asset, reference_version, reference_generating \
             FROM recurring_characters WHERE id = $1 FOR UPDATE",
        )
        .bind(id.0)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CharacterError::NotFound)?;
        if row.try_get::<bool, _>("reference_generating")? {
            return Err(CharacterError::Generating);
        }
        let niche = NicheId::from(row.try_get::<i64, _>("niche_id")?);
        let old: Option<String> = row.try_get("reference_asset")?;
        let version = row.try_get::<i32, _>("reference_version")? + 1;
        let key = reference_key(id, version, extension);
        self.assets
            .write_niche(niche, &key, bytes)
            .await
            .map_err(|error| Error::Internal(format!("file error: {error}")))?;
        store_reference(&mut tx, id, &key, version, ReferenceSource::Uploaded, now).await?;
        tx.commit().await?;
        self.remove_niche_file(niche, old).await;
        tracing::info!(character = id.0, "Character Reference uploaded");
        Ok(())
    }

    /// The Character Reference file of `id`, if it has one.
    pub async fn character_reference_file(
        &self,
        id: CharacterId,
    ) -> Result<Option<PathBuf>, Error> {
        let row =
            sqlx::query("SELECT niche_id, reference_asset FROM recurring_characters WHERE id = $1")
                .bind(id.0)
                .fetch_optional(&self.pool)
                .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let niche = NicheId::from(row.try_get::<i64, _>("niche_id")?);
        Ok(row
            .try_get::<Option<String>, _>("reference_asset")?
            .map(|key| self.assets.niche_path(niche, &key)))
    }

    /// Runs a `character.reference` job: generates the Character Reference
    /// if it is still asked for, stores it, and records what it cost to the
    /// Niche in one transaction. A failure that will not go away is shown on
    /// the Character.
    pub(crate) async fn make_character_reference_now(&self, job: &Job) -> Result<(), Error> {
        let Some(id) = job.payload["character"].as_i64().map(CharacterId) else {
            return self
                .fail_job(job, "invalid character.reference payload")
                .await;
        };
        let error = match self.make_character_reference(id).await {
            Ok(()) => return self.complete_job(job).await,
            Err(error) => error,
        };
        let now = self.clock.now();
        let message = error.to_string();
        if let Some(run_at) = self.retry_at(job, &error, now) {
            tracing::warn!(character = id.0, %message, "Character Reference failed; retrying");
            let mut conn = self.pool.acquire().await?;
            Queue::retry(&mut conn, job, &message, run_at, now).await?;
            return Ok(());
        }
        tracing::error!(character = id.0, %message, "Character Reference failed");
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "UPDATE recurring_characters SET reference_generating = false, reference_error = $2 \
             WHERE id = $1",
        )
        .bind(id.0)
        .bind(&message)
        .execute(&mut *tx)
        .await?;
        if Queue::fail(&mut tx, job, &message, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }

    async fn make_character_reference(&self, id: CharacterId) -> Result<(), StepError> {
        let row = sqlx::query(
            "SELECT niche_id, name, look FROM recurring_characters \
             WHERE id = $1 AND reference_generating",
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            // Already made (a repeated job), or the Character is gone.
            return Ok(());
        };
        let niche_id = NicheId::from(row.try_get::<i64, _>("niche_id")?);
        let name: String = row.try_get("name")?;
        let Some(niche) = self.niche(niche_id).await? else {
            return Ok(());
        };
        let request = reference_request(&niche, &name, &row.try_get::<String, _>("look")?);
        let slot = self.provider_slots.take(niche.style.image_provider()).await;
        let billed = self.providers.images.generate(&request).await?;
        drop(slot);

        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let current = sqlx::query(
            "SELECT reference_asset, reference_version FROM recurring_characters \
             WHERE id = $1 AND reference_generating FOR UPDATE",
        )
        .bind(id.0)
        .fetch_optional(&mut *tx)
        .await?;
        let charge = ledger::Charge {
            production_id: None,
            niche_id: Some(niche_id.get()),
            provider: billed.provider,
            capability: Capability::Image,
            step: LEDGER_STEP.to_owned(),
            cost: billed.cost,
            estimate: billed.estimate,
            tokens: billed.tokens,
            note: format!("Character Reference · {name}"),
        };
        // Paid for even when the Character was deleted meanwhile.
        ledger::record(&mut tx, &charge, now).await?;
        let Some(current) = current else {
            tx.commit().await?;
            return Ok(());
        };
        let old: Option<String> = current.try_get("reference_asset")?;
        let version = current.try_get::<i32, _>("reference_version")? + 1;
        let key = reference_key(id, version, billed.value.extension);
        self.assets
            .write_niche(niche_id, &key, &billed.value.bytes)
            .await?;
        store_reference(&mut tx, id, &key, version, ReferenceSource::Generated, now).await?;
        tx.commit().await?;
        self.remove_niche_file(niche_id, old).await;
        tracing::info!(character = id.0, "Character Reference generated");
        Ok(())
    }

    async fn remove_niche_file(&self, niche: NicheId, key: Option<String>) {
        if let Some(key) = key {
            let _ = tokio::fs::remove_file(self.assets.niche_path(niche, &key)).await;
        }
    }
}

/// What the image model is asked for a Character Reference: the
/// Character's look as one full-body figure on a plain background, in the
/// Niche's visual style, on the Niche's image model.
pub(crate) fn reference_request(niche: &Niche, name: &str, look: &str) -> ImageRequest {
    let (width, height) = REFERENCE_SIZE;
    ImageRequest {
        prompt: format!(
            "Character reference of {name}: {look}\n\nA single character, full body, facing \
             the camera, neutral expression, plain neutral background, even lighting, no text."
        ),
        style: niche.style.visual_style.prompt().to_owned(),
        model: niche.style.image_model.clone(),
        width,
        height,
        references: Vec::new(),
    }
}

fn reference_job(id: CharacterId, now: time::OffsetDateTime) -> NewJob {
    NewJob::new(
        CHARACTER_REFERENCE,
        serde_json::json!({ "character": id.0 }),
        now,
    )
    .spending(true)
}

fn character_dir(id: CharacterId) -> String {
    format!("characters/{}", id.0)
}

fn reference_key(id: CharacterId, version: i32, extension: &str) -> String {
    format!("{}/reference-{version}.{extension}", character_dir(id))
}

async fn store_reference(
    tx: &mut sqlx::PgConnection,
    id: CharacterId,
    key: &str,
    version: i32,
    source: ReferenceSource,
    now: time::OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE recurring_characters SET reference_asset = $2, reference_version = $3, \
         reference_source = $4, reference_generating = false, reference_error = NULL, \
         updated_at = $5 WHERE id = $1",
    )
    .bind(id.0)
    .bind(key)
    .bind(version)
    .bind(source.code())
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// The file extension of a PNG, JPEG, or WebP image, from its first bytes.
fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Locks the Niche of the Recurring Character `id` in `tx`.
async fn lock_niche_of(
    tx: &mut sqlx::PgConnection,
    id: CharacterId,
) -> Result<NicheId, CharacterError> {
    let niche: i64 = sqlx::query_scalar(
        "SELECT n.id FROM niches n JOIN recurring_characters c ON c.niche_id = n.id \
         WHERE c.id = $1 FOR UPDATE OF n",
    )
    .bind(id.0)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CharacterError::NotFound)?;
    Ok(NicheId::from(niche))
}

/// The settings trimmed, or every problem with them. `this` is the
/// Character being edited, whose own name and voice are not taken.
async fn validate(
    tx: &mut sqlx::PgConnection,
    niche: NicheId,
    this: Option<CharacterId>,
    settings: CharacterSettings,
) -> Result<(CharacterSettings, CharacterVoice), CharacterError> {
    let settings = CharacterSettings {
        name: settings.name.trim().to_owned(),
        look: settings.look.trim().to_owned(),
        role: settings.role.trim().to_owned(),
        voice: settings.voice.and_then(|voice| {
            Some(CharacterVoice {
                id: crate::narrator_voices::qualified(&voice.id)?,
                name: voice.name.trim().to_owned(),
            })
        }),
    };
    let others = sqlx::query(
        "SELECT name, voice_id FROM recurring_characters \
         WHERE niche_id = $1 AND id IS DISTINCT FROM $2 ORDER BY id",
    )
    .bind(niche.get())
    .bind(this.map(|id| id.0))
    .fetch_all(&mut *tx)
    .await?;
    let mut problems = Vec::new();
    if settings.name.is_empty() {
        problems.push(CharacterProblem::NameMissing);
    } else if settings.name.chars().count() > MAX_CHARACTER_NAME {
        problems.push(CharacterProblem::NameTooLong {
            max: MAX_CHARACTER_NAME,
        });
    } else {
        let lower = settings.name.to_lowercase();
        for other in &others {
            if other.try_get::<String, _>("name")?.to_lowercase() == lower {
                problems.push(CharacterProblem::NameTaken);
                break;
            }
        }
    }
    if settings.look.is_empty() {
        problems.push(CharacterProblem::LookMissing);
    }
    match &settings.voice {
        None => problems.push(CharacterProblem::VoiceMissing),
        Some(voice) => {
            for other in &others {
                if other.try_get::<String, _>("voice_id")? == voice.id {
                    problems.push(CharacterProblem::VoiceTaken {
                        by: other.try_get("name")?,
                    });
                    break;
                }
            }
        }
    }
    match (problems.is_empty(), settings.voice.clone()) {
        (true, Some(voice)) => Ok((settings, voice)),
        _ => Err(CharacterError::Invalid(problems)),
    }
}

fn character_from_row(row: &PgRow) -> Result<RecurringCharacter, Error> {
    let source: Option<String> = row.try_get("reference_source")?;
    let voice_id: String = row.try_get("voice_id")?;
    Ok(RecurringCharacter {
        id: CharacterId(row.try_get("id")?),
        niche: NicheId::from(row.try_get::<i64, _>("niche_id")?),
        name: row.try_get("name")?,
        look: row.try_get("look")?,
        role: row.try_get("role")?,
        voice: (!voice_id.is_empty()).then(|| CharacterVoice {
            id: voice_id,
            name: row.try_get("voice_name").unwrap_or_default(),
        }),
        reference: CharacterReference {
            file: row
                .try_get::<Option<String>, _>("reference_asset")?
                .map(|key| key.rsplit('/').next().unwrap_or_default().to_owned()),
            source: source.as_deref().and_then(ReferenceSource::from_code),
            generating: row.try_get("reference_generating")?,
            error: row.try_get("reference_error")?,
        },
        usage: CharacterUsage {
            videos: u32::try_from(row.try_get::<i64, _>("videos")?).unwrap_or(0),
            of_videos: u32::try_from(row.try_get::<i64, _>("of_videos")?).unwrap_or(0),
        },
    })
}
