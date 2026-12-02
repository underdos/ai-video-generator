//! Step 6, sound: Background Music for the Story's mood, as long as the
//! voiced Story. Sound Effects join this step in Slice 5.
//!
//! Music is generated when a music provider is available (US 76). When
//! generation is unavailable or refuses, a track is picked by mood from
//! the Niche's local music library instead (US 77), for nothing.

use providers::Capability;
use providers::music::MusicRequest;
use sqlx::Row;

use super::{StepContext, StepError, StepOutcome};
use crate::music_library::pick_track;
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
    if story.try_get::<Option<String>, _>("music_asset")?.is_none() {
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
                set_music(&mut tx, production, &key).await?;
                ctx.charge(&mut tx, Capability::Music, &billed, "Background Music")
                    .await?;
                tx.commit().await?;
                ctx.log(format!("Background Music dibuat · {mood}")).await?;
            }
            Err(error) if !error.retryable => {
                detail = from_library(ctx, &mood, error).await?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(StepOutcome::Advance { detail })
}

/// Copies a track for `mood` from the Niche's music library into the
/// Production, after generation failed with `generation_error`. Returns
/// the step's detail.
async fn from_library(
    ctx: &StepContext<'_>,
    mood: &str,
    generation_error: providers::ProviderError,
) -> Result<String, StepError> {
    let Some(folder) = &ctx.production.niche.style.music_folder else {
        return Err(generation_error.into());
    };
    let seed = u64::try_from(ctx.production.id.get()).unwrap_or_default();
    let picked = pick_track(folder, mood, seed).await.map_err(|problem| {
        StepError::Studio(Error::Internal(format!(
            "no Background Music: generation failed ({generation_error}) and the music \
             library {} is not usable: {problem}",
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
    set_music(&mut tx, ctx.production.id.get(), &key).await?;
    tx.commit().await?;
    ctx.log(format!("Background Music dari {note}")).await?;
    Ok(format!("Mood: {mood} · {note}"))
}

async fn set_music(
    tx: &mut sqlx::PgConnection,
    production: i64,
    key: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE stories SET music_asset = $2 WHERE production_id = $1")
        .bind(production)
        .bind(key)
        .execute(tx)
        .await?;
    Ok(())
}
