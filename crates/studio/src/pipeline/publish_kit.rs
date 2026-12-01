//! Step 8, Publish Kit: title, description, and hashtags from the writer,
//! and a thumbnail (for now the first Scene's still).

use providers::Capability;
use providers::writer::PublishKitBrief;
use sqlx::Row;

use super::{StepContext, StepError, StepOutcome};
use crate::AssetKind;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let production = ctx.production.id.get();
    let has_kit: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM publish_kits WHERE production_id = $1)")
            .bind(production)
            .fetch_one(ctx.pool())
            .await?;
    if !has_kit {
        let story_title: String =
            sqlx::query_scalar("SELECT title FROM stories WHERE production_id = $1")
                .bind(production)
                .fetch_one(ctx.pool())
                .await?;
        let transcript: Vec<String> = sqlx::query_scalar(
            "SELECT l.text FROM lines l JOIN scenes s ON s.id = l.scene_id \
             WHERE s.production_id = $1 ORDER BY s.position, l.position",
        )
        .bind(production)
        .fetch_all(ctx.pool())
        .await?;
        let brief = PublishKitBrief {
            idea: ctx.production.idea.clone(),
            story_title,
            language: ctx.production.niche.settings.language.code().to_owned(),
            transcript: transcript.join(" "),
        };
        let billed = ctx.providers().writer.write_publish_kit(&brief).await?;
        let kit = &billed.value;
        let mut tx = ctx.begin().await?;
        sqlx::query(
            "INSERT INTO publish_kits (production_id, title, description, hashtags, created_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(production)
        .bind(&kit.title)
        .bind(&kit.description)
        .bind(&kit.hashtags)
        .bind(ctx.now())
        .execute(&mut *tx)
        .await?;
        ctx.charge(&mut tx, Capability::Writing, &billed, "Publish Kit")
            .await?;
        tx.commit().await?;
    }

    let first_still = sqlx::query(
        "SELECT still_asset FROM scenes WHERE production_id = $1 AND still_asset IS NOT NULL \
         ORDER BY position LIMIT 1",
    )
    .bind(production)
    .fetch_optional(ctx.pool())
    .await?;
    if let Some(row) = first_still {
        let still: String = row.try_get("still_asset")?;
        let extension = still.rsplit('.').next().unwrap_or("png");
        let key = format!("thumbnail.{extension}");
        if !ctx.has_asset(&key).await? {
            let bytes = tokio::fs::read(ctx.asset_path(&still)).await?;
            let mut tx = ctx.begin().await?;
            ctx.store_asset(&mut tx, &key, AssetKind::Final, &bytes)
                .await?;
            tx.commit().await?;
        }
    }
    ctx.log("Publish Kit siap").await?;
    Ok(StepOutcome::Advance {
        detail: "Judul, deskripsi, hashtag".into(),
    })
}
