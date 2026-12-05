//! Step 6, sound: Background Music for the Story's mood, as long as the
//! voiced Story, and the Sound Effects the Story marks.
//!
//! Where the music comes from follows the Niche's [`MusicMode`]: generated
//! for the mood (US 76) and charged to the ledger, picked by mood from the
//! Niche's local music library for nothing (US 77), or generated with the
//! library as the fallback when generation is unavailable: it refuses, or
//! keeps failing until the step's last attempt.
//!
//! Each Sound Effect is generated once (US 79) and charged to the ledger,
//! unless the Niche turned Sound Effects off. One the provider refuses is
//! left out of the video (logged) instead of failing the Production.

use providers::music::MusicRequest;
use providers::sound_effects::SoundEffectRequest;
use providers::{Capability, ProviderError};
use sqlx::Row;

use super::{StepContext, StepError, StepOutcome};
use crate::Provider;
use crate::music_library::pick_track;
use crate::niche_music::{MusicMode, MusicOrigin, origin_slug};
use crate::{AssetKind, Error};

/// What the Background Music still costs a Production: nothing once it has
/// music or when its Niche uses only its library, else the music source's
/// quote for the Story's mood and voiced length (US 65).
pub(crate) async fn quote(
    conn: &mut sqlx::PgConnection,
    providers: &providers::Providers,
    production: crate::ProductionId,
    mode: MusicMode,
) -> Result<providers::Cost, sqlx::Error> {
    if mode == MusicMode::Library {
        return Ok(providers::Cost::ZERO);
    }
    let story = sqlx::query(
        "SELECT mood, music_asset IS NOT NULL AS made, \
         (SELECT COALESCE(sum(duration_ms), 0)::BIGINT FROM scenes WHERE production_id = $1) \
             AS duration_ms \
         FROM stories WHERE production_id = $1",
    )
    .bind(production.get())
    .fetch_optional(conn)
    .await?;
    let Some(story) = story else {
        return Ok(providers::Cost::ZERO);
    };
    if story.try_get::<bool, _>("made")? {
        return Ok(providers::Cost::ZERO);
    }
    let request = MusicRequest {
        mood: story.try_get("mood")?,
        duration_ms: u32::try_from(story.try_get::<i64, _>("duration_ms")?).unwrap_or(u32::MAX),
    };
    Ok(providers.music.quote(&request))
}

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let mut detail = background_music(ctx).await?;
    if ctx.production.niche.sound_effects {
        let made = sound_effects(ctx).await?;
        if made > 0 {
            detail.push_str(&format!(" · {made} Sound Effect"));
        }
    }
    Ok(StepOutcome::Advance { detail })
}

/// Generates every Sound Effect of the Story not made (or refused) yet.
/// Returns how many the Production has.
async fn sound_effects(ctx: &StepContext<'_>) -> Result<i64, StepError> {
    let production = ctx.production.id.get();
    let pending = sqlx::query(
        "SELECT e.id, e.scene_id, e.description, e.duration_ms FROM sound_effects e \
         JOIN scenes s ON s.id = e.scene_id \
         WHERE s.production_id = $1 AND e.asset IS NULL AND e.error IS NULL \
         ORDER BY s.position, e.position",
    )
    .bind(production)
    .fetch_all(ctx.pool())
    .await?;
    for effect in &pending {
        let id: i64 = effect.try_get("id")?;
        let scene: i64 = effect.try_get("scene_id")?;
        let description: String = effect.try_get("description")?;
        let request = SoundEffectRequest {
            description: description.clone(),
            duration_ms: u32::try_from(effect.try_get::<i32, _>("duration_ms")?).unwrap_or(1),
        };
        let made = ctx
            .paid(Provider::ElevenLabs)
            .await?
            .sound_effects
            .sound_effect(&request)
            .await;
        match made {
            Ok(billed) => {
                let key = format!("scene-{scene}/sound-effect-{id}.{}", billed.value.extension);
                let mut tx = ctx.begin().await?;
                ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
                    .await?;
                sqlx::query("UPDATE sound_effects SET asset = $2 WHERE id = $1")
                    .bind(id)
                    .bind(&key)
                    .execute(&mut *tx)
                    .await?;
                ctx.charge(
                    &mut tx,
                    Capability::SoundEffects,
                    &billed,
                    &format!("Sound Effect · {description}"),
                )
                .await?;
                tx.commit().await?;
            }
            Err(error) if !error.retryable => {
                sqlx::query("UPDATE sound_effects SET error = $2 WHERE id = $1")
                    .bind(id)
                    .bind(&error.message)
                    .execute(ctx.pool())
                    .await?;
                ctx.log(format!("Sound Effect dilewati · {description}: {error}"))
                    .await?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    let made: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sound_effects e JOIN scenes s ON s.id = e.scene_id \
         WHERE s.production_id = $1 AND e.asset IS NOT NULL",
    )
    .bind(production)
    .fetch_one(ctx.pool())
    .await?;
    if !pending.is_empty() && made > 0 {
        ctx.log(format!("{made} Sound Effect dibuat")).await?;
    }
    Ok(made)
}

/// Background Music for the Story, unless it has some. Returns the step's
/// detail.
async fn background_music(ctx: &StepContext<'_>) -> Result<String, StepError> {
    let production = ctx.production.id.get();
    let story = sqlx::query(
        "SELECT mood, music_asset, \
         (SELECT COALESCE(sum(duration_ms), 0)::BIGINT FROM scenes WHERE production_id = $1) \
             AS duration_ms \
         FROM stories WHERE production_id = $1",
    )
    .bind(production)
    .fetch_one(ctx.pool())
    .await?;
    let mood: String = story.try_get("mood")?;
    let mut detail = format!("Mood: {mood}");
    if story.try_get::<Option<String>, _>("music_asset")?.is_some() {
        return Ok(detail);
    }
    let mode = ctx.production.niche.music.source;
    if mode == MusicMode::Library {
        return from_library(ctx, &mood, None).await;
    }
    let duration_ms: i64 = story.try_get("duration_ms")?;
    let request = MusicRequest {
        mood: mood.clone(),
        duration_ms: u32::try_from(duration_ms).unwrap_or(u32::MAX),
    };
    let generated = ctx
        .paid(Provider::ElevenLabs)
        .await?
        .music
        .music(&request)
        .await;
    match generated {
        Ok(billed) => {
            let key = format!("music.{}", billed.value.extension);
            let mut tx = ctx.begin().await?;
            ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
                .await?;
            set_music(&mut tx, production, &key, MusicOrigin::Generated).await?;
            ctx.charge(
                &mut tx,
                Capability::Music,
                &billed,
                &format!("Background Music · {mood}"),
            )
            .await?;
            tx.commit().await?;
            ctx.log(format!("Background Music dibuat · {mood}")).await?;
            detail = format!("Mood: {mood} · dibuat AI");
        }
        // Generation is unavailable: it refused, or kept failing until the
        // step's retries ran out.
        Err(error)
            if mode == MusicMode::GeneratedOrLibrary && (!error.retryable || ctx.last_attempt) =>
        {
            detail = from_library(ctx, &mood, Some(error)).await?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(detail)
}

/// Copies a track for `mood` from the Niche's music library into the
/// Production, either because the Niche uses only its library or after
/// generation failed with `generation_error`. Returns the step's detail.
async fn from_library(
    ctx: &StepContext<'_>,
    mood: &str,
    generation_error: Option<ProviderError>,
) -> Result<String, StepError> {
    let why = match &generation_error {
        Some(error) => format!("generation failed ({error})"),
        None => "the Niche uses only its music library".to_owned(),
    };
    let Some(folder) = &ctx.production.niche.style.music_folder else {
        return Err(match generation_error {
            Some(error) => error.into(),
            None => StepError::Studio(Error::Internal(format!(
                "no Background Music: {why}, but the Niche has no music library"
            ))),
        });
    };
    // A reopen that changes the music picks another track when it can.
    let seed = u64::try_from(ctx.production.id.get()).unwrap_or_default()
        + u64::from(ctx.production.reopens);
    let picked = pick_track(folder, mood, seed).await.map_err(|problem| {
        StepError::Studio(Error::Internal(format!(
            "no Background Music: {why} and the music library {} is not usable: {problem}",
            folder.display()
        )))
    })?;
    let bytes = tokio::fs::read(&picked.path).await?;
    let extension = picked
        .path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let key = format!("music.{extension}");
    let file = picked
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let tag = picked.mood.as_deref().unwrap_or("tanpa mood");
    let note = format!("library · {tag} · {file}");

    let mut tx = ctx.begin().await?;
    ctx.store_asset(&mut tx, &key, AssetKind::Working, &bytes)
        .await?;
    set_music(&mut tx, ctx.production.id.get(), &key, MusicOrigin::Library).await?;
    tx.commit().await?;
    ctx.log(format!("Background Music dari {note}")).await?;
    Ok(format!("Mood: {mood} · {note}"))
}

async fn set_music(
    tx: &mut sqlx::PgConnection,
    production: i64,
    key: &str,
    origin: MusicOrigin,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE stories SET music_asset = $2, music_source = $3 WHERE production_id = $1")
        .bind(production)
        .bind(key)
        .bind(origin_slug(origin))
        .execute(tx)
        .await?;
    Ok(())
}
