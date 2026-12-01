//! Step 3, voicing: every Line is voiced, then each Scene's duration is set
//! from its voiced Lines (audio-first timeline, ADR-0004). The duration-fit
//! loop (±10% of the target) extends this step.

use providers::Capability;
use providers::speech::SpeechRequest;
use sqlx::Row;

use super::{StepContext, StepError, StepOutcome, clock_time};
use crate::AssetKind;

/// Silence after each Line before the next one starts.
const LINE_GAP_MS: i32 = 150;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let lines = sqlx::query(
        "SELECT l.id, l.text, l.voice_asset IS NOT NULL AS voiced \
         FROM lines l JOIN scenes s ON s.id = l.scene_id \
         WHERE s.production_id = $1 ORDER BY s.position, l.position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    let language = ctx.production.niche.settings.language.code();
    for (number, line) in (1..).zip(&lines) {
        if line.try_get::<bool, _>("voiced")? {
            continue;
        }
        let id: i64 = line.try_get("id")?;
        let request = SpeechRequest {
            text: line.try_get("text")?,
            voice: String::new(),
            language: language.to_owned(),
        };
        let billed = ctx.providers().speech.speak(&request).await?;
        let voiced = &billed.value;
        let key = format!("line-{id}/voice.{}", voiced.audio.extension);
        let words = serde_json::Value::Array(
            voiced
                .words
                .iter()
                .map(|word| {
                    serde_json::json!({
                        "word": word.word,
                        "start_ms": word.start_ms,
                        "end_ms": word.end_ms,
                    })
                })
                .collect(),
        );
        let mut tx = ctx.begin().await?;
        ctx.store_asset(&mut tx, &key, AssetKind::Working, &voiced.audio.bytes)
            .await?;
        sqlx::query(
            "UPDATE lines SET voice_asset = $2, duration_ms = $3, words = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(&key)
        .bind(i32::try_from(voiced.duration_ms.max(1)).unwrap_or(i32::MAX))
        .bind(words)
        .execute(&mut *tx)
        .await?;
        ctx.charge(
            &mut tx,
            Capability::Speech,
            &billed,
            format!("Line {number}"),
        )
        .await?;
        tx.commit().await?;
    }

    let total_ms = fit_scenes(ctx).await?;
    let detail = format!("{} Line · {}", lines.len(), clock_time(total_ms));
    ctx.log(format!("{detail} disuarakan")).await?;
    Ok(StepOutcome::Advance { detail })
}

/// Places every Line in its Scene back to back and sets each Scene's
/// duration to cover them. Returns the total duration in milliseconds.
async fn fit_scenes(ctx: &StepContext<'_>) -> Result<i64, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT s.id AS scene_id, l.id AS line_id, l.duration_ms \
         FROM scenes s JOIN lines l ON l.scene_id = s.id \
         WHERE s.production_id = $1 ORDER BY s.position, l.position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    let mut tx = ctx.begin().await?;
    let mut total: i64 = 0;
    let mut scene: Option<(i64, i32)> = None;
    for row in &rows {
        let scene_id: i64 = row.try_get("scene_id")?;
        let line_id: i64 = row.try_get("line_id")?;
        let duration: i32 = row.try_get::<Option<i32>, _>("duration_ms")?.unwrap_or(1);
        let cursor = match scene {
            Some((current, cursor)) if current == scene_id => cursor,
            previous => {
                if let Some((id, length)) = previous {
                    set_scene_duration(&mut tx, id, length).await?;
                    total += i64::from(length);
                }
                0
            }
        };
        sqlx::query("UPDATE lines SET start_ms = $2 WHERE id = $1")
            .bind(line_id)
            .bind(cursor)
            .execute(&mut *tx)
            .await?;
        scene = Some((scene_id, cursor + duration + LINE_GAP_MS));
    }
    if let Some((id, length)) = scene {
        set_scene_duration(&mut tx, id, length).await?;
        total += i64::from(length);
    }
    tx.commit().await?;
    Ok(total)
}

async fn set_scene_duration(
    tx: &mut sqlx::PgConnection,
    scene: i64,
    duration_ms: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE scenes SET duration_ms = $2 WHERE id = $1")
        .bind(scene)
        .bind(duration_ms.max(1))
        .execute(tx)
        .await?;
    Ok(())
}
