//! Step 6, sound: Background Music for the Story's mood, as long as the
//! voiced Story. Sound Effects join this step in Slice 5.
//!
//! Where the music comes from follows the Niche's [`MusicMode`]: generated
//! for the mood (US 76) and charged to the ledger, picked by mood from the
//! Niche's local music library for nothing (US 77), or generated with the
//! library as the fallback when generation is unavailable or refuses.

use providers::music::MusicRequest;
use providers::{Capability, ProviderError};
use sqlx::Row;

use super::{StepContext, StepError, StepOutcome};
use crate::music_library::pick_track;
use crate::niche_music::{MusicMode, MusicOrigin, origin_slug};
use crate::{AssetKind, Error};

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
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
        return Ok(StepOutcome::Advance { detail });
    }
    let mode = ctx.production.niche.music.source;
    if mode == MusicMode::Library {
        detail = from_library(ctx, &mood, None).await?;
        return Ok(StepOutcome::Advance { detail });
    }
    let duration_ms: i64 = story.try_get("duration_ms")?;
    let request = MusicRequest {
        mood: mood.clone(),
        duration_ms: u32::try_from(duration_ms).unwrap_or(u32::MAX),
    };
    match ctx.providers().music.music(&request).await {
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
        Err(error) if !error.retryable && mode == MusicMode::GeneratedOrLibrary => {
            detail = from_library(ctx, &mood, Some(error)).await?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(StepOutcome::Advance { detail })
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
    let seed = u64::try_from(ctx.production.id.get()).unwrap_or_default();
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
