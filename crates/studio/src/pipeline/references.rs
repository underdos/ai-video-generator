//! Character References in the Storyboard step (spec #1, US 56, 57).
//!
//! Before the stills, every new Character of the Cast gets a Character
//! Reference, drawn from how the Story shows it, in the Niche's style and
//! paid to the Production. Recurring Characters reuse the reference their
//! Niche keeps and are never drawn again here. A still is made with the
//! references of the Characters in its Scene: those who speak in it, and
//! those its visual description names.
//!
//! At the Storyboard Gate a new Character's reference can be made again
//! ([`Studio::regenerate_reference_now`]); the stills it is in are then
//! made again from the new one.

use providers::image::ImageRequest;
use providers::{Capability, Media};
use queue::{Job, NewJob, Queue};
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use super::{StepContext, StepError, log_event, regenerate_still_job};
use crate::cast::{self, CastRole};
use crate::recurring_characters::reference_request;
use crate::{
    AssetKind, Error, NewCharacterId, Niche, ProductionId, ReferenceKind, Step,
    StoryboardCharacter, Studio,
};

/// The job kind that makes a new Character's reference again at the
/// Storyboard Gate.
pub(crate) const REGENERATE_REFERENCE: &str = "storyboard.regenerate_reference";

/// How many Scenes describe a new Character to the image model.
const DESCRIBING_SCENES: usize = 3;

/// A Character Reference, as a still is drawn from it.
#[derive(Debug, Clone)]
pub(crate) struct Reference {
    pub name: String,
    pub image: Media,
}

/// A Scene, as far as who is in it goes.
struct SceneCast {
    id: i64,
    visual_description: String,
    /// Who speaks its Lines (`None` for the Narrator).
    speakers: Vec<Option<String>>,
}

impl SceneCast {
    /// The Character `name` speaks in the Scene, or its visual description
    /// names it (as a whole word, case-insensitively).
    fn shows(&self, name: &str) -> bool {
        let name = cast::key(name);
        self.speakers
            .iter()
            .flatten()
            .any(|speaker| cast::key(speaker) == name)
            || names(&self.visual_description, &name)
    }
}

/// `text` contains `name` (lower-case) as whole words.
fn names(text: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let text = text.to_lowercase();
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The Characters of the Cast of `production` with their Character
/// References, in Cast order (Recurring, then new). The Narrator has none.
pub(crate) async fn characters(
    conn: &mut PgConnection,
    production: ProductionId,
    niche: &Niche,
) -> Result<Vec<StoryboardCharacter>, sqlx::Error> {
    let members = cast::cast(&mut *conn, production, niche).await?;
    let mut characters = Vec::new();
    for member in members {
        let Some(name) = member.name else {
            continue;
        };
        let row = match member.role {
            CastRole::Narrator => continue,
            CastRole::Recurring(id) => sqlx::query(
                "SELECT id, reference_asset, reference_generating AS regenerating, \
                 reference_error FROM recurring_characters WHERE id = $1",
            )
            .bind(id.get()),
            CastRole::New => sqlx::query(
                "SELECT id, reference_asset, reference_regenerating AS regenerating, \
                 reference_error FROM production_characters \
                 WHERE production_id = $1 AND lower(name) = lower($2)",
            )
            .bind(production.get())
            .bind(name.trim().to_owned()),
        }
        .fetch_optional(&mut *conn)
        .await?;
        let Some(row) = row else {
            continue;
        };
        let id: i64 = row.try_get("id")?;
        characters.push(StoryboardCharacter {
            kind: match member.role {
                CastRole::Recurring(id) => ReferenceKind::Recurring(id),
                _ => ReferenceKind::New(NewCharacterId::from(id)),
            },
            name,
            reference: row.try_get("reference_asset")?,
            regenerating: row.try_get("regenerating")?,
            error: row.try_get("reference_error")?,
        });
    }
    Ok(characters)
}

/// Makes the Character Reference of every new Character without one, then
/// gives the references each Scene's still is drawn from, by Scene id.
pub(super) async fn prepare(
    ctx: &StepContext<'_>,
) -> Result<Vec<(i64, Vec<Reference>)>, StepError> {
    let mut conn = ctx.pool().acquire().await?;
    let characters = characters(&mut conn, ctx.production.id, &ctx.production.niche).await?;
    let scenes = scenes(&mut conn, ctx.production.id).await?;
    drop(conn);
    let mut references = Vec::new();
    for character in characters {
        let file = match (character.kind, character.reference.clone()) {
            (_, Some(file)) => file,
            (ReferenceKind::New(id), None) => make(ctx, id, &character.name, &scenes).await?,
            (ReferenceKind::Recurring(_), None) => {
                ctx.log(format!(
                    "{} belum punya Character Reference; still dibuat tanpa referensinya",
                    character.name
                ))
                .await?;
                continue;
            }
        };
        if let Some(image) = load(ctx, character.kind, &file).await {
            references.push(Reference {
                name: character.name,
                image,
            });
        }
    }
    Ok(scenes
        .iter()
        .map(|scene| (scene.id, of_scene(scene, &references)))
        .collect())
}

/// The references the still of `scene` is drawn from.
pub(super) async fn for_scene(
    ctx: &StepContext<'_>,
    scene: i64,
) -> Result<Vec<Reference>, StepError> {
    let mut conn = ctx.pool().acquire().await?;
    let characters = characters(&mut conn, ctx.production.id, &ctx.production.niche).await?;
    let scenes = scenes(&mut conn, ctx.production.id).await?;
    drop(conn);
    let Some(scene) = scenes.iter().find(|candidate| candidate.id == scene) else {
        return Ok(Vec::new());
    };
    let mut references = Vec::new();
    for character in characters {
        if !scene.shows(&character.name) {
            continue;
        }
        let Some(file) = &character.reference else {
            continue;
        };
        if let Some(image) = load(ctx, character.kind, file).await {
            references.push(Reference {
                name: character.name,
                image,
            });
        }
    }
    Ok(references)
}

fn of_scene(scene: &SceneCast, references: &[Reference]) -> Vec<Reference> {
    references
        .iter()
        .filter(|reference| scene.shows(&reference.name))
        .cloned()
        .collect()
}

/// Every Scene of `production` in Story order, with who speaks in it.
async fn scenes(
    conn: &mut PgConnection,
    production: ProductionId,
) -> Result<Vec<SceneCast>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT s.id, s.visual_description, l.character FROM scenes s \
         LEFT JOIN lines l ON l.scene_id = s.id \
         WHERE s.production_id = $1 ORDER BY s.position, l.position",
    )
    .bind(production.get())
    .fetch_all(conn)
    .await?;
    let mut scenes: Vec<SceneCast> = Vec::new();
    for row in rows {
        let id: i64 = row.try_get("id")?;
        let speaker: Option<String> = row.try_get("character")?;
        match scenes.last_mut() {
            Some(scene) if scene.id == id => scene.speakers.push(speaker),
            _ => scenes.push(SceneCast {
                id,
                visual_description: row.try_get("visual_description")?,
                speakers: vec![speaker],
            }),
        }
    }
    Ok(scenes)
}

/// The reference image `file` of a Character of `kind`, if it can be read.
async fn load(ctx: &StepContext<'_>, kind: ReferenceKind, file: &str) -> Option<Media> {
    let path = match kind {
        ReferenceKind::Recurring(_) => ctx.studio.assets.niche_path(ctx.production.niche.id, file),
        ReferenceKind::New(_) => ctx.asset_path(file),
    };
    let bytes = tokio::fs::read(&path).await.ok()?;
    let extension = match path.extension().and_then(|ext| ext.to_str()) {
        Some("jpg" | "jpeg") => "jpg",
        Some("webp") => "webp",
        _ => "png",
    };
    Some(Media { bytes, extension })
}

/// What the image model is asked for a new Character's reference: the
/// Character as the Story's Scenes show it, in the Niche's style.
fn request(niche: &Niche, name: &str, scenes: &[SceneCast]) -> ImageRequest {
    let shown: Vec<&str> = scenes
        .iter()
        .filter(|scene| scene.shows(name))
        .map(|scene| scene.visual_description.trim())
        .filter(|description| !description.is_empty())
        .take(DESCRIBING_SCENES)
        .collect();
    let look = if shown.is_empty() {
        "a character in this story".to_owned()
    } else {
        format!("as the story shows them: {}", shown.join(" / "))
    };
    reference_request(niche, name, &look)
}

/// Makes and stores the first reference of the new Character `id`, paid
/// in the same transaction. Returns its asset key.
async fn make(
    ctx: &StepContext<'_>,
    id: NewCharacterId,
    name: &str,
    scenes: &[SceneCast],
) -> Result<String, StepError> {
    let billed = ctx
        .providers()
        .images
        .generate(&request(&ctx.production.niche, name, scenes))
        .await?;
    let mut tx = ctx.begin().await?;
    let version = sqlx::query_scalar::<_, i32>(
        "SELECT reference_version FROM production_characters WHERE id = $1 FOR UPDATE",
    )
    .bind(id.get())
    .fetch_one(&mut *tx)
    .await?
        + 1;
    let key = reference_key(id, version, billed.value.extension);
    ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
        .await?;
    sqlx::query(
        "UPDATE production_characters SET reference_asset = $2, reference_version = $3 \
         WHERE id = $1",
    )
    .bind(id.get())
    .bind(&key)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    ctx.charge(
        &mut tx,
        Capability::Image,
        &billed,
        format!("Character Reference · {name}"),
    )
    .await?;
    tx.commit().await?;
    ctx.log(format!("Character Reference · {name} dibuat"))
        .await?;
    Ok(key)
}

fn reference_key(id: NewCharacterId, version: i32, extension: &str) -> String {
    format!("character-{}/reference-{version}.{extension}", id.get())
}

/// The job that makes the reference of the new Character `character`
/// again.
pub(crate) fn regenerate_reference_job(
    production: ProductionId,
    character: i64,
    dry_run: bool,
    now: OffsetDateTime,
) -> NewJob {
    NewJob::new(
        REGENERATE_REFERENCE,
        serde_json::json!({ "production": production.get(), "character": character }),
        now,
    )
    .spending(!dry_run)
}

/// Makes the reference of the new Character `character` again, if it is
/// still asked for. The new reference replaces the old one once it is
/// stored and paid for; the same transaction asks for every still the
/// Character is in to be made again.
async fn regenerate(ctx: &StepContext<'_>, character: i64) -> Result<(), StepError> {
    let production = ctx.production.id;
    let row = sqlx::query(
        "SELECT name, reference_asset, reference_version FROM production_characters \
         WHERE id = $1 AND production_id = $2 AND reference_regenerating",
    )
    .bind(character)
    .bind(production.get())
    .fetch_optional(ctx.pool())
    .await?;
    let Some(row) = row else {
        // Already made (a repeated job), or no longer asked for.
        return Ok(());
    };
    let name: String = row.try_get("name")?;
    let old: Option<String> = row.try_get("reference_asset")?;
    let version = row.try_get::<i32, _>("reference_version")? + 1;
    let mut conn = ctx.pool().acquire().await?;
    let scenes = scenes(&mut conn, production).await?;
    drop(conn);
    let billed = ctx
        .providers()
        .images
        .generate(&request(&ctx.production.niche, &name, &scenes))
        .await?;
    let key = reference_key(
        NewCharacterId::from(character),
        version,
        billed.value.extension,
    );

    let now = ctx.now();
    let mut tx = ctx.begin().await?;
    ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
        .await?;
    sqlx::query(
        "UPDATE production_characters SET reference_asset = $2, reference_version = $3, \
         reference_regenerating = false, reference_error = NULL WHERE id = $1",
    )
    .bind(character)
    .bind(&key)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    if let Some(old) = &old {
        sqlx::query("DELETE FROM production_assets WHERE production_id = $1 AND key = $2")
            .bind(production.get())
            .bind(old)
            .execute(&mut *tx)
            .await?;
    }
    ctx.charge(
        &mut tx,
        Capability::Image,
        &billed,
        format!("Character Reference · {name} · ulang"),
    )
    .await?;
    let shown: Vec<i64> = scenes
        .iter()
        .filter(|scene| scene.shows(&name))
        .map(|scene| scene.id)
        .collect();
    let redraw: Vec<i64> = sqlx::query_scalar(
        "UPDATE scenes SET still_regenerating = true, still_error = NULL \
         WHERE id = ANY($1) AND production_id = $2 AND NOT still_regenerating RETURNING id",
    )
    .bind(&shown)
    .bind(production.get())
    .fetch_all(&mut *tx)
    .await?;
    for scene in redraw {
        Queue::enqueue(
            &mut tx,
            &regenerate_still_job(production, scene, ctx.production.dry_run, now),
        )
        .await?;
    }
    tx.commit().await?;
    if let Some(old) = old {
        let _ = tokio::fs::remove_file(ctx.asset_path(&old)).await;
    }
    ctx.log(format!("Character Reference · {name} dibuat ulang"))
        .await?;
    Ok(())
}

impl Studio {
    /// Runs a `storyboard.regenerate_reference` job. A failure that will
    /// not go away leaves the old reference and records why on the
    /// Character; the Production keeps waiting at the Storyboard Gate.
    pub(crate) async fn regenerate_reference_now(&self, job: &Job) -> Result<(), Error> {
        let production = job.payload["production"].as_i64().map(ProductionId::from);
        let character = job.payload["character"].as_i64();
        let (Some(production), Some(character)) = (production, character) else {
            return self
                .fail_job(job, "invalid storyboard.regenerate_reference payload")
                .await;
        };
        let Some(record) = self.production_record(production).await? else {
            return self.complete_job(job).await;
        };
        let ctx = StepContext {
            studio: self,
            production: record,
            step: Step::Storyboard,
            last_attempt: self.retry_policy.retry_at(job, self.clock.now()).is_none(),
        };
        let error = match regenerate(&ctx, character).await {
            Ok(()) => return self.complete_job(job).await,
            Err(error) => error,
        };
        let now = self.clock.now();
        let message = error.to_string();
        if let Some(run_at) = self.retry_at(job, &error, now) {
            tracing::warn!(production = production.get(), character, %message, "Character Reference failed; retrying");
            let mut conn = self.pool.acquire().await?;
            Queue::retry(&mut conn, job, &message, run_at, now).await?;
            return Ok(());
        }
        tracing::error!(production = production.get(), character, %message, "Character Reference failed");
        let mut tx = self.pool.begin().await?;
        let name: Option<String> = sqlx::query_scalar(
            "UPDATE production_characters SET reference_regenerating = false, \
             reference_error = $3 WHERE id = $1 AND production_id = $2 RETURNING name",
        )
        .bind(character)
        .bind(production.get())
        .bind(&message)
        .fetch_optional(&mut *tx)
        .await?;
        let note = format!(
            "Character Reference · {} gagal dibuat ulang: {message}",
            name.unwrap_or_default()
        );
        log_event(&mut tx, production, Step::Storyboard, &note, now).await?;
        if Queue::fail(&mut tx, job, &message, now).await? {
            tx.commit().await?;
        }
        Ok(())
    }
}
