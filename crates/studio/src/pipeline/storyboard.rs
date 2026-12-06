//! Step 4, Storyboard: Character References first (`references`), then one
//! still per Scene in the Niche's visual style, drawn from the references
//! of the Characters in the Scene, plus each Scene's voiced
//! Lines mixed into one audio file for playback next to its still, ending
//! at the Storyboard Gate. While the gate waits, the Operator can have a
//! single Scene's still made again ([`regenerate`]).

use std::time::Duration;

use compositor::PlacedAudio;
use providers::Capability;
use providers::image::ImageRequest;
use sqlx::Row;

use super::gates::{self, Gate};
use super::references::{self, Reference};
use super::{StepContext, StepError, StepOutcome};
use crate::{AssetKind, Format, Niche};

/// Asset key of every voiced Line on one track, for *Putar semua*.
pub(crate) const VOICE_TRACK: &str = "storyboard/voices.m4a";

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let scenes = sqlx::query(
        "SELECT id, position, visual_description, still_asset IS NOT NULL AS drawn, \
         audio_asset IS NOT NULL AS mixed, still_regenerating, duration_ms \
         FROM scenes WHERE production_id = $1 ORDER BY position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    let references = references::prepare(ctx).await?;
    for scene in &scenes {
        let id: i64 = scene.try_get("id")?;
        if scene.try_get::<bool, _>("still_regenerating")? {
            // A reopen asked for this Scene's still again, with feedback.
            regenerate(ctx, id).await?;
            continue;
        }
        if scene.try_get::<bool, _>("drawn")? {
            continue;
        }
        let number = scene.try_get::<i32, _>("position")? + 1;
        ctx.at_scene(u32::try_from(number).unwrap_or(0));
        let request = still_request(
            &ctx.production.niche,
            ctx.production.format,
            &scene.try_get::<String, _>("visual_description")?,
            None,
            references
                .iter()
                .find(|(scene, _)| *scene == id)
                .map_or(&[][..], |(_, references)| references.as_slice()),
        );
        let billed = ctx
            .paid(ctx.production.niche.style.image_provider())
            .await?
            .images
            .generate(&request)
            .await?;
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
    mix_scene_audio(ctx).await?;
    // The Storyboard Gate shows which Scenes become Motion Clips and what
    // they cost, so the visuals are planned before it.
    if let Some(estimate) = super::visuals::plan(ctx).await? {
        return Ok(StepOutcome::BudgetPause { estimate });
    }
    gates::review(ctx, Gate::Storyboard, format!("{} still", scenes.len())).await
}

/// What the image model is asked for one Scene's still: its visual
/// description (and the Operator's feedback) in the Niche's visual style,
/// on the Niche's image model, at the Format's frame size, drawn from the
/// Character References of the Characters in the Scene.
pub(crate) fn still_request(
    niche: &Niche,
    format: Format,
    visual_description: &str,
    feedback: Option<&str>,
    references: &[Reference],
) -> ImageRequest {
    let mut prompt = match feedback.map(str::trim) {
        Some(feedback) if !feedback.is_empty() => {
            format!("{visual_description}\n\nArahan: {feedback}")
        }
        _ => visual_description.to_owned(),
    };
    if !references.is_empty() {
        let names: Vec<&str> = references
            .iter()
            .map(|reference| reference.name.as_str())
            .collect();
        prompt.push_str(&format!(
            "\n\nCharacter References, in order: {}. Keep each Character's face, hair, \
             body, and clothes exactly as their reference image shows.",
            names.join(", ")
        ));
    }
    let (width, height) = format.aspect_ratio.frame_size();
    ImageRequest {
        prompt,
        style: niche.style.visual_style.prompt().to_owned(),
        model: niche.style.image_model.clone(),
        width,
        height,
        references: references
            .iter()
            .map(|reference| reference.image.clone())
            .collect(),
    }
}

/// Mixes each Scene's voiced Lines into one audio file per Scene, and all
/// of them into the voice track. Costs nothing; skips what is mixed.
async fn mix_scene_audio(ctx: &StepContext<'_>) -> Result<(), StepError> {
    let rows = sqlx::query(
        "SELECT s.id AS scene_id, s.duration_ms AS scene_ms, s.audio_asset, \
         l.voice_asset, l.start_ms \
         FROM scenes s JOIN lines l ON l.scene_id = s.id \
         WHERE s.production_id = $1 ORDER BY s.position, l.position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;

    // (scene, length, mixed already, its Lines within the Scene)
    let mut scenes: Vec<(i64, Duration, bool, Vec<PlacedAudio>)> = Vec::new();
    for row in &rows {
        let scene: i64 = row.try_get("scene_id")?;
        let Some(voice) = row.try_get::<Option<String>, _>("voice_asset")? else {
            continue;
        };
        let start = millis(row.try_get::<Option<i32>, _>("start_ms")?.unwrap_or(0));
        let placed = PlacedAudio {
            path: ctx.asset_path(&voice),
            start,
        };
        match scenes.last_mut() {
            Some((id, _, _, lines)) if *id == scene => lines.push(placed),
            _ => scenes.push((
                scene,
                millis(row.try_get::<Option<i32>, _>("scene_ms")?.unwrap_or(1)),
                row.try_get::<Option<String>, _>("audio_asset")?.is_some(),
                vec![placed],
            )),
        }
    }

    let compositor = &ctx.studio.compositor;
    let mut track = Vec::new();
    let mut offset = Duration::ZERO;
    for (scene, length, mixed, lines) in &scenes {
        track.extend(lines.iter().map(|line| PlacedAudio {
            path: line.path.clone(),
            start: offset + line.start,
        }));
        offset += *length;
        if *mixed {
            continue;
        }
        let key = format!("scene-{scene}/voices.m4a");
        let output = ctx.asset_path(&key);
        ctx.studio.assets.prepare(&output).await?;
        compositor.mix_audio(lines, *length, &output).await?;
        let mut tx = ctx.begin().await?;
        ctx.record_asset(&mut tx, &key, AssetKind::Working).await?;
        sqlx::query("UPDATE scenes SET audio_asset = $2 WHERE id = $1")
            .bind(scene)
            .bind(&key)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    if !track.is_empty() && !ctx.has_asset(VOICE_TRACK).await? {
        let output = ctx.asset_path(VOICE_TRACK);
        ctx.studio.assets.prepare(&output).await?;
        compositor.mix_audio(&track, offset, &output).await?;
        let mut tx = ctx.begin().await?;
        ctx.record_asset(&mut tx, VOICE_TRACK, AssetKind::Working)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}

fn millis(ms: i32) -> Duration {
    Duration::from_millis(u64::try_from(ms).unwrap_or(0))
}

/// Makes the still of `scene` again, with the Operator's feedback, if it
/// is still asked for. The new still replaces the old one only once it is
/// stored and paid for, in one transaction.
pub(super) async fn regenerate(ctx: &StepContext<'_>, scene: i64) -> Result<(), StepError> {
    let row = sqlx::query(
        "SELECT position, visual_description, still_asset, still_feedback, still_version \
         FROM scenes WHERE id = $1 AND production_id = $2 AND still_regenerating",
    )
    .bind(scene)
    .bind(ctx.production.id.get())
    .fetch_optional(ctx.pool())
    .await?;
    let Some(row) = row else {
        // Already made (a repeated job), or no longer asked for.
        return Ok(());
    };
    let number = row.try_get::<i32, _>("position")? + 1;
    let old: Option<String> = row.try_get("still_asset")?;
    let feedback: Option<String> = row.try_get("still_feedback")?;
    let version = row.try_get::<i32, _>("still_version")? + 1;
    let references = references::for_scene(ctx, scene).await?;
    let request = still_request(
        &ctx.production.niche,
        ctx.production.format,
        &row.try_get::<String, _>("visual_description")?,
        feedback.as_deref(),
        &references,
    );
    let billed = ctx
        .paid(ctx.production.niche.style.image_provider())
        .await?
        .images
        .generate(&request)
        .await?;
    let key = format!("scene-{scene}/still-{version}.{}", billed.value.extension);

    let mut tx = ctx.begin().await?;
    ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
        .await?;
    sqlx::query(
        "UPDATE scenes SET still_asset = $2, still_version = $3, still_regenerating = false, \
         still_error = NULL WHERE id = $1",
    )
    .bind(scene)
    .bind(&key)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    if let Some(old) = &old {
        sqlx::query("DELETE FROM production_assets WHERE production_id = $1 AND key = $2")
            .bind(ctx.production.id.get())
            .bind(old)
            .execute(&mut *tx)
            .await?;
    }
    ctx.charge(
        &mut tx,
        Capability::Image,
        &billed,
        format!("Scene {number} · still ulang"),
    )
    .await?;
    tx.commit().await?;
    if let Some(old) = old {
        let _ = tokio::fs::remove_file(ctx.asset_path(&old)).await;
    }
    ctx.log(format!("Scene {number} · still dibuat ulang"))
        .await?;
    Ok(())
}

/// Gives up making the still of `scene` again: the old still stays, and
/// the Scene records why. Returns the activity log note.
pub(super) async fn give_up(
    tx: &mut sqlx::PgConnection,
    production: crate::ProductionId,
    scene: i64,
    message: &str,
) -> Result<String, sqlx::Error> {
    let number: Option<i32> = sqlx::query_scalar(
        "UPDATE scenes SET still_regenerating = false, still_error = $3 \
         WHERE id = $1 AND production_id = $2 RETURNING position + 1",
    )
    .bind(scene)
    .bind(production.get())
    .bind(message)
    .fetch_optional(tx)
    .await?;
    Ok(format!(
        "Scene {} · still gagal dibuat ulang: {message}",
        number.unwrap_or_default()
    ))
}
