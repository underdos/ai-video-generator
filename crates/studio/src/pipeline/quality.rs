//! The Quality Check of each Scene visual, in the Visuals step (US 73–75).
//!
//! A Motion Clip is made, then judged by a frame from the middle of each of
//! its clips. A failing one is thrown away and made again, until the
//! Niche's attempts are used up or the Video Budget cannot pay for another
//! attempt; the Scene is then Downgraded to an Animated Still. An Animated
//! Still (planned, or after a Downgrade) is judged by its still; when it
//! fails, the step pauses for the Operator (`crate::quality_check`).
//!
//! Every check is recorded with its cost in one transaction, together with
//! what it decided (the failure, the cleared clips, the Downgrade), so a
//! step run again after a crash neither checks nor pays for anything twice.

use std::time::Duration;

use providers::quality::{QualityRequest, QualitySubject, Verdict};
use providers::{Billed, Capability, Cost, Media};

use super::visuals::{self, PlannedScene};
use super::{StepContext, StepError};
use crate::Provider;
use crate::storyboard_gate::VisualKind;
use crate::{Error, QualityCheckSettings, StepState};

/// Quality Checks Scene `index` of `scenes` unless it is already decided,
/// making its Motion Clip (again) as needed. Returns the Scene's number
/// when its Animated Still failed and the Production must pause.
pub(super) async fn check_scene(
    ctx: &StepContext<'_>,
    scenes: &mut [PlannedScene],
    index: usize,
    model: Option<&str>,
    settings: QualityCheckSettings,
) -> Result<Option<u32>, StepError> {
    match scenes[index].quality_status.as_deref() {
        None => {}
        // Waiting for the Operator already (not expected while running).
        Some("failed") => return Ok(Some(scenes[index].number)),
        Some(_) => return Ok(None),
    }
    if let (VisualKind::MotionClip, Some(model)) = (scenes[index].kind, model) {
        check_motion_clip(ctx, scenes, index, model, settings.max_attempts).await?;
    }
    check_still(ctx, &mut scenes[index]).await
}

/// Makes and judges the Motion Clip of Scene `index` until it passes or
/// the Scene is Downgraded.
async fn check_motion_clip(
    ctx: &StepContext<'_>,
    scenes: &mut [PlannedScene],
    index: usize,
    model: &str,
    max_attempts: u8,
) -> Result<(), StepError> {
    let max_attempts = u32::from(max_attempts.max(1));
    loop {
        let scene = &scenes[index];
        let attempt = scene.quality_attempts + 1;
        running_detail(
            ctx,
            &format!(
                "Scene {} · percobaan {attempt}/{max_attempts}",
                scene.number
            ),
        )
        .await?;
        let clips = visuals::make_motion_clip(ctx, scene, model).await?;
        let video = ctx.providers().video.as_ref();
        let lengths = visuals::clip_lengths(scene.duration, video.longest_clip(model));
        let mut frames = Vec::with_capacity(clips.len());
        for (number, key) in clips.iter().enumerate() {
            let middle = lengths
                .get(number)
                .map_or(Duration::ZERO, |length| *length / 2);
            let frame = format!("scene-{}/quality-{}.jpg", scene.id, number + 1);
            frames.push(inspection_frame(ctx, key, Some(middle), &frame).await?);
        }
        let billed = judge(ctx, scene, QualitySubject::MotionClip, frames).await?;
        let note = format!("Scene {} · Quality Check Motion Clip", scene.number);

        let mut tx = ctx.begin().await?;
        ctx.charge(&mut tx, Capability::Quality, &billed, note)
            .await?;
        if billed.value.passed {
            sqlx::query(
                "UPDATE scenes SET quality_status = 'passed', quality_note = $2 WHERE id = $1",
            )
            .bind(scene.id)
            .bind(&billed.value.summary)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            ctx.log(format!(
                "Scene {} · Motion Clip lolos Quality Check: {}",
                scene.number, billed.value.summary
            ))
            .await?;
            scenes[index].quality_status = Some("passed".into());
            return Ok(());
        }

        let reason = reason(&billed.value);
        sqlx::query(
            "UPDATE scenes SET quality_attempts = quality_attempts + 1, \
             quality_reasons = array_append(quality_reasons, $2), clip_assets = '{}' \
             WHERE id = $1",
        )
        .bind(scene.id)
        .bind(&reason)
        .execute(&mut *tx)
        .await?;
        let downgrade = if attempt >= max_attempts {
            Some(format!(
                "Scene {} · Motion Clip gagal Quality Check {attempt}× ({reason}) → \
                 di-Downgrade ke Animated Still",
                scene.number
            ))
        } else if !retry_fits(ctx, &mut tx, scenes, index, model).await? {
            Some(format!(
                "Scene {} · Motion Clip gagal Quality Check ({reason}); Video Budget tidak cukup \
                 untuk mencoba lagi → di-Downgrade ke Animated Still",
                scene.number
            ))
        } else {
            None
        };
        if downgrade.is_some() {
            sqlx::query(
                "UPDATE scenes SET visual_kind = 'animated_still', downgraded = true \
                 WHERE id = $1",
            )
            .bind(scene.id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;

        let number = scene.number;
        let scene = &mut scenes[index];
        scene.quality_attempts = attempt;
        scene.clips.clear();
        match downgrade {
            Some(message) => {
                scene.kind = VisualKind::AnimatedStill;
                ctx.log(message).await?;
                return Ok(());
            }
            None => {
                ctx.log(format!(
                    "Scene {number} · Motion Clip gagal Quality Check (percobaan \
                     {attempt}/{max_attempts}): {reason} — dibuat ulang"
                ))
                .await?;
            }
        }
    }
}

/// Whether the Video Budget pays for one more attempt at Scene `index`'s
/// Motion Clip, with every later Motion Clip still to be made.
async fn retry_fits(
    ctx: &StepContext<'_>,
    tx: &mut sqlx::PgConnection,
    scenes: &[PlannedScene],
    index: usize,
    model: &str,
) -> Result<bool, StepError> {
    let video = ctx.providers().video.as_ref();
    let spent = ledger::production_total(tx, ctx.production.id.get()).await?;
    let retry = visuals::motion_clip_cost(
        video,
        model,
        &PlannedScene {
            clips: Vec::new(),
            ..scenes[index].clone()
        },
    );
    let later: Cost = scenes
        .iter()
        .skip(index + 1)
        .filter(|scene| scene.kind == VisualKind::MotionClip && scene.quality_status.is_none())
        .map(|scene| visuals::motion_clip_cost(video, model, scene))
        .sum();
    let budget = Cost::from_cents(ctx.production.video_budget.cents());
    Ok(spent + retry + later <= budget)
}

/// Judges the still of an Animated Still Scene (made again first when the
/// Operator asked). Returns the Scene's number when it failed.
async fn check_still(
    ctx: &StepContext<'_>,
    scene: &mut PlannedScene,
) -> Result<Option<u32>, StepError> {
    if scene.quality_status.is_some() {
        return Ok(None);
    }
    if scene.still_regenerating {
        super::storyboard::regenerate(ctx, scene.id).await?;
        scene.still = sqlx::query_scalar("SELECT still_asset FROM scenes WHERE id = $1")
            .bind(scene.id)
            .fetch_one(ctx.pool())
            .await?;
        scene.still_regenerating = false;
    }
    running_detail(ctx, &format!("Scene {} · Animated Still", scene.number)).await?;
    let still = scene
        .still
        .clone()
        .ok_or_else(|| StepError::Studio(Error::Internal("a Scene's still is missing".into())))?;
    let frame = format!("scene-{}/quality-still.jpg", scene.id);
    let frames = vec![inspection_frame(ctx, &still, None, &frame).await?];
    let billed = judge(ctx, scene, QualitySubject::Still, frames).await?;
    let note = format!("Scene {} · Quality Check Animated Still", scene.number);

    let mut tx = ctx.begin().await?;
    ctx.charge(&mut tx, Capability::Quality, &billed, note)
        .await?;
    if billed.value.passed {
        let status = if scene.quality_attempts > 0 {
            "downgraded"
        } else {
            "passed"
        };
        sqlx::query("UPDATE scenes SET quality_status = $2, quality_note = $3 WHERE id = $1")
            .bind(scene.id)
            .bind(status)
            .bind(&billed.value.summary)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        scene.quality_status = Some(status.into());
        ctx.log(format!(
            "Scene {} · Animated Still lolos Quality Check: {}",
            scene.number, billed.value.summary
        ))
        .await?;
        return Ok(None);
    }
    let reason = reason(&billed.value);
    sqlx::query(
        "UPDATE scenes SET quality_status = 'failed', \
         quality_reasons = array_append(quality_reasons, $2) WHERE id = $1",
    )
    .bind(scene.id)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    scene.quality_status = Some("failed".into());
    ctx.log(format!(
        "Scene {} · Animated Still gagal Quality Check: {reason}",
        scene.number
    ))
    .await?;
    Ok(Some(scene.number))
}

/// Asks the Quality Check about `frames` of `scene`.
async fn judge(
    ctx: &StepContext<'_>,
    scene: &PlannedScene,
    subject: QualitySubject,
    frames: Vec<Media>,
) -> Result<Billed<Verdict>, StepError> {
    let request = QualityRequest {
        subject,
        visual_description: scene.visual_description.clone(),
        style: ctx.production.niche.style.visual_style.prompt().to_owned(),
        frames,
    };
    Ok(ctx
        .paid(Provider::Anthropic)
        .await?
        .quality
        .check(&request)
        .await?)
}

/// A small JPEG of the asset `key` (an image, or a video at `at`), made at
/// the scratch key `frame` and removed once read.
async fn inspection_frame(
    ctx: &StepContext<'_>,
    key: &str,
    at: Option<Duration>,
    frame: &str,
) -> Result<Media, StepError> {
    let path = ctx.asset_path(frame);
    ctx.studio.assets.prepare(&path).await?;
    ctx.studio
        .compositor
        .inspection_frame(&ctx.asset_path(key), at, &path)
        .await?;
    let bytes = tokio::fs::read(&path).await?;
    let _ = tokio::fs::remove_file(&path).await;
    Ok(Media {
        bytes,
        extension: "jpg",
    })
}

/// Why a verdict failed, in one line.
fn reason(verdict: &Verdict) -> String {
    if verdict.defects.is_empty() {
        verdict.summary.clone()
    } else {
        verdict.defects.join(", ")
    }
}

/// Shows `detail` on the running Visuals step.
async fn running_detail(ctx: &StepContext<'_>, detail: &str) -> Result<(), StepError> {
    let mut conn = ctx.pool().acquire().await?;
    super::set_step_state(
        &mut conn,
        ctx.production.id,
        ctx.step,
        StepState::Running,
        Some(detail),
        ctx.now(),
    )
    .await?;
    Ok(())
}
