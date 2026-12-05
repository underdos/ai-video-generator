//! Step 8, Publish Kit: title, description, and hashtags from the writer
//! in the Niche language, thumbnail options taken from the stills of
//! Scenes spread over the Story, and the Publish Kit as a text file to
//! download. All of it is kept with the Final Video (US 83–85).

use providers::Capability;
use providers::writer::PublishKitBrief;
use sqlx::Row;

use super::{StepContext, StepError, StepOutcome};
use crate::AssetKind;
use crate::Provider;

/// How many thumbnail options the Operator chooses from.
const THUMBNAIL_OPTIONS: usize = 3;

/// Asset key of the Publish Kit's text file.
pub(crate) const PUBLISH_KIT_FILE: &str = "publish-kit.txt";

/// Asset keys of thumbnail options start with this, e.g. `thumbnail-2.png`.
pub(crate) const THUMBNAIL_PREFIX: &str = "thumbnail-";

/// The reminder to tick the platform's AI/synthetic content label (US 84).
pub const AI_LABEL_REMINDER: &str = "Saat upload, centang “Altered or synthetic content” \
     (YouTube) / “AI-generated” (TikTok, Instagram).";

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let production = ctx.production.id.get();
    let kit = sqlx::query(
        "SELECT title, description, hashtags FROM publish_kits WHERE production_id = $1",
    )
    .bind(production)
    .fetch_optional(ctx.pool())
    .await?;
    let (title, description, hashtags): (String, String, Vec<String>) = match kit {
        Some(row) => (
            row.try_get("title")?,
            row.try_get("description")?,
            row.try_get("hashtags")?,
        ),
        None => {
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
            let billed = ctx
                .paid(Provider::Anthropic)
                .await?
                .writer
                .write_publish_kit(&brief)
                .await?;
            let kit = billed.value.clone();
            let mut tx = ctx.begin().await?;
            sqlx::query(
                "INSERT INTO publish_kits (production_id, title, description, hashtags, \
                 created_at) VALUES ($1, $2, $3, $4, $5)",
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
            (kit.title, kit.description, kit.hashtags)
        }
    };

    let stills: Vec<String> = sqlx::query_scalar(
        "SELECT still_asset FROM scenes WHERE production_id = $1 AND still_asset IS NOT NULL \
         ORDER BY position",
    )
    .bind(production)
    .fetch_all(ctx.pool())
    .await?;
    for (number, still) in spread(&stills, THUMBNAIL_OPTIONS).into_iter().enumerate() {
        let extension = still.rsplit('.').next().unwrap_or("png");
        let key = format!("{THUMBNAIL_PREFIX}{}.{extension}", number + 1);
        if !ctx.has_asset(&key).await? {
            let bytes = tokio::fs::read(ctx.asset_path(still)).await?;
            let mut tx = ctx.begin().await?;
            ctx.store_asset(&mut tx, &key, AssetKind::Final, &bytes)
                .await?;
            tx.commit().await?;
        }
    }

    if !ctx.has_asset(PUBLISH_KIT_FILE).await? {
        let text = publish_kit_text(&title, &description, &hashtags);
        let mut tx = ctx.begin().await?;
        ctx.store_asset(&mut tx, PUBLISH_KIT_FILE, AssetKind::Final, text.as_bytes())
            .await?;
        tx.commit().await?;
    }
    ctx.log("Publish Kit siap").await?;
    Ok(StepOutcome::Advance {
        detail: "Judul, deskripsi, hashtag".into(),
    })
}

/// Up to `count` of `items`, spread evenly from the first to the last.
fn spread<T>(items: &[T], count: usize) -> Vec<&T> {
    match (items.len(), count) {
        (0, _) | (_, 0) => Vec::new(),
        (len, count) if len <= count => items.iter().collect(),
        (_, 1) => vec![&items[0]],
        (len, count) => (0..count)
            .map(|i| &items[i * (len - 1) / (count - 1)])
            .collect(),
    }
}

/// The Publish Kit as the Operator downloads it.
fn publish_kit_text(title: &str, description: &str, hashtags: &[String]) -> String {
    let hashtags = hashtags
        .iter()
        .map(|tag| format!("#{tag}"))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "JUDUL\n{title}\n\nDESKRIPSI\n{description}\n\nHASHTAG\n{hashtags}\n\n\
         LABEL KONTEN AI\nJangan lupa label konten AI. {AI_LABEL_REMINDER}\n"
    )
}
