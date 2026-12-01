//! Step 4, Storyboard: one still per Scene in the Niche's visual style
//! (Character References join here in Slice 3), ending at the Storyboard
//! Gate.

use providers::Capability;
use providers::image::ImageRequest;
use sqlx::Row;

use super::gates::{self, Gate};
use super::{StepContext, StepError, StepOutcome};
use crate::AssetKind;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let scenes = sqlx::query(
        "SELECT id, position, visual_description, still_asset IS NOT NULL AS drawn \
         FROM scenes WHERE production_id = $1 ORDER BY position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    let (width, height) = ctx.production.format.aspect_ratio.frame_size();
    for scene in &scenes {
        if scene.try_get::<bool, _>("drawn")? {
            continue;
        }
        let id: i64 = scene.try_get("id")?;
        let number = scene.try_get::<i32, _>("position")? + 1;
        let request = ImageRequest {
            prompt: scene.try_get("visual_description")?,
            style: String::new(),
            model: String::new(),
            width,
            height,
        };
        let billed = ctx.providers().images.generate(&request).await?;
        let key = format!("scene-{id}/still.{}", billed.value.extension);
        let mut tx = ctx.begin().await?;
        ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
            .await?;
        sqlx::query("UPDATE scenes SET still_asset = $2 WHERE id = $1")
            .bind(id)
            .bind(&key)
            .execute(&mut *tx)
            .await?;
        ctx.charge(
            &mut tx,
            Capability::Image,
            &billed,
            format!("Scene {number} · still"),
        )
        .await?;
        tx.commit().await?;
        ctx.log(format!("Scene {number} · still dibuat")).await?;
    }
    gates::review(ctx, Gate::Storyboard, format!("{} still", scenes.len())).await
}
