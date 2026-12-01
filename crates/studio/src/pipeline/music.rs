//! Step 6, sound: Background Music for the Story's mood, as long as the
//! voiced Story. Sound Effects join this step in Slice 5.

use providers::Capability;
use providers::music::MusicRequest;
use sqlx::Row;

use super::{StepContext, StepError, StepOutcome};
use crate::AssetKind;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let production = ctx.production.id.get();
    let story = sqlx::query(
        "SELECT mood, music_asset IS NOT NULL AS scored, \
         (SELECT COALESCE(sum(duration_ms), 0)::BIGINT FROM scenes WHERE production_id = $1) \
             AS duration_ms \
         FROM stories WHERE production_id = $1",
    )
    .bind(production)
    .fetch_one(ctx.pool())
    .await?;
    let mood: String = story.try_get("mood")?;
    if !story.try_get::<bool, _>("scored")? {
        let duration_ms: i64 = story.try_get("duration_ms")?;
        let request = MusicRequest {
            mood: mood.clone(),
            duration_ms: u32::try_from(duration_ms).unwrap_or(u32::MAX),
        };
        let billed = ctx.providers().music.music(&request).await?;
        let key = format!("music.{}", billed.value.extension);
        let mut tx = ctx.begin().await?;
        ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
            .await?;
        sqlx::query("UPDATE stories SET music_asset = $2 WHERE production_id = $1")
            .bind(production)
            .bind(&key)
            .execute(&mut *tx)
            .await?;
        ctx.charge(&mut tx, Capability::Music, &billed, "Background Music")
            .await?;
        tx.commit().await?;
        ctx.log(format!("Background Music dipilih · {mood}"))
            .await?;
    }
    Ok(StepOutcome::Advance {
        detail: format!("Mood: {mood}"),
    })
}
