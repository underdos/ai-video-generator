//! Render: a coded Niche's Coded Scenes rendered to clips (spec #75, ticket
//! #82). A generated Niche has nothing to render and passes at once.
//!
//! - **Resolution:** 1080 px on the short side, or 720 px when the last
//!   coded Production's render ratio (render time / duration) was above 10.
//!   The choice, and the ratio that decided it, are stored on the
//!   Production, and so is the ratio this Production measures.
//! - **Failures:** a Scene whose render fails or times out is tried once
//!   more, then Downgraded to a flagged Title Card (from its Brief's words)
//!   that is rendered instead. The Production goes on.
//! - **One at a time:** the renderer's semaphore holds every render of the
//!   worker to one; a render that has to wait says so (`RenderStatus`).

use std::sync::Arc;

use renderer::templates::{Template, scene_html};
use renderer::{RenderError, RenderRequest, Renderer};

use super::coded::{self, CodedScene};
use super::{StepContext, StepError, StepOutcome};
use crate::AssetKind;

/// A coded Production renders at [`REDUCED_SHORT_SIDE`] when the last one's
/// ratio was above this.
pub const SLOW_RENDER_RATIO: f64 = 10.0;
pub(crate) const FULL_SHORT_SIDE: u32 = 1080;
pub(crate) const REDUCED_SHORT_SIDE: u32 = 720;

/// The short side a Production renders at, given the ratio of the last
/// coded Production that measured one.
pub(crate) fn short_side_for(previous_ratio: Option<f64>) -> u32 {
    match previous_ratio {
        Some(ratio) if ratio > SLOW_RENDER_RATIO => REDUCED_SHORT_SIDE,
        _ => FULL_SHORT_SIDE,
    }
}

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    if ctx.production.niche.style.visual_source.is_coded() {
        // Boxed, like Visuals: a Chromium render's future is large.
        Box::pin(coded_render(ctx)).await
    } else {
        Ok(StepOutcome::Advance {
            detail: "Tanpa render · visual hasil generate".into(),
        })
    }
}

/// The resolution of this Production: the one it chose before (a step run
/// again keeps its clips' size), else from the last coded Production's
/// ratio. Stores the choice.
async fn choose_short_side(ctx: &StepContext<'_>) -> Result<u32, StepError> {
    let id = ctx.production.id.get();
    let chosen: Option<i32> =
        sqlx::query_scalar("SELECT render_short_side FROM productions WHERE id = $1")
            .bind(id)
            .fetch_one(ctx.pool())
            .await?;
    if let Some(side) = chosen.and_then(|side| u32::try_from(side).ok()) {
        return Ok(side);
    }
    let previous: Option<f64> = sqlx::query_scalar(
        "SELECT render_ratio FROM productions \
         WHERE visual_source = 'coded' AND render_ratio IS NOT NULL AND id <> $1 \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(id)
    .fetch_optional(ctx.pool())
    .await?
    .flatten();
    let side = short_side_for(previous);
    sqlx::query(
        "UPDATE productions SET render_short_side = $2, render_basis_ratio = $3 WHERE id = $1",
    )
    .bind(id)
    .bind(i32::try_from(side).unwrap_or(i32::MAX))
    .bind(previous)
    .execute(ctx.pool())
    .await?;
    match previous {
        Some(ratio) if side == REDUCED_SHORT_SIDE => {
            ctx.log(format!(
                "Render {side}p · render terakhir {ratio:.1}× durasi (di atas {SLOW_RENDER_RATIO:.0}×)"
            ))
            .await?;
        }
        Some(ratio) => {
            ctx.log(format!(
                "Render {side}p · render terakhir {ratio:.1}× durasi (di bawah {SLOW_RENDER_RATIO:.0}×)"
            ))
            .await?;
        }
        None => {
            ctx.log(format!("Render {side}p · belum ada render sebelumnya"))
                .await?;
        }
    }
    Ok(side)
}

/// Render, for a coded Niche: each Scene at the chosen resolution.
async fn coded_render(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let renderer = ctx.studio.renderer()?;
    let short_side = choose_short_side(ctx).await?;
    let (width, height) = ctx.production.format.aspect_ratio.frame_size_at(short_side);
    let scenes = coded::coded_scenes(ctx).await?;
    let outcome = render_scenes(ctx, &renderer, &scenes, (width, height)).await;
    ctx.studio.render_live.finish(ctx.production.id);
    outcome?;
    let downgraded = scenes_flagged(ctx).await?;
    let detail = if downgraded == 0 {
        format!("{} Scene dirender · {short_side}p", scenes.len())
    } else {
        format!(
            "{} Scene dirender · {short_side}p · {downgraded} Title Card",
            scenes.len()
        )
    };
    Ok(StepOutcome::Advance { detail })
}

async fn scenes_flagged(ctx: &StepContext<'_>) -> Result<i64, StepError> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM scenes WHERE production_id = $1 AND title_card")
            .bind(ctx.production.id.get())
            .fetch_one(ctx.pool())
            .await?,
    )
}

async fn render_scenes(
    ctx: &StepContext<'_>,
    renderer: &Renderer,
    scenes: &[CodedScene],
    (width, height): (u32, u32),
) -> Result<(), StepError> {
    for scene in scenes {
        ctx.at_scene(scene.number);
        if scene.clip.is_some() {
            continue;
        }
        let html_key = scene
            .html
            .clone()
            .ok_or_else(|| coded::internal(format!("Scene {} has no Coded Scene", scene.number)))?;
        let mut downgraded = false;
        let mut result = render_once(ctx, renderer, scene, &html_key, (width, height)).await;
        if let Err(error) = &result {
            if !worth_retrying(error) {
                return result.map(|_| ());
            }
            ctx.log(format!(
                "Scene {} · render gagal ({error}), dicoba lagi",
                scene.number
            ))
            .await?;
            result = render_once(ctx, renderer, scene, &html_key, (width, height)).await;
        }
        let made = match result {
            Ok(made) => made,
            Err(error) if worth_retrying(&error) => {
                ctx.log(format!(
                    "Scene {} · render gagal 2× ({error}) · di-Downgrade ke Title Card",
                    scene.number
                ))
                .await?;
                downgrade(ctx, scene, &html_key, &error.to_string()).await?;
                downgraded = true;
                render_once(ctx, renderer, scene, &html_key, (width, height)).await?
            }
            Err(error) => return Err(error),
        };
        record_clip(ctx, scene, &made, downgraded).await?;
        coded::log_page_problems(ctx, scene.number, &made.report).await?;
        let seconds = made.elapsed.as_secs_f64();
        ctx.log(format!(
            "Scene {} · render {width}×{height} selesai ({seconds:.0} dtk · {:.1}× durasi)",
            scene.number, made.render_ratio
        ))
        .await?;
    }
    Ok(())
}

/// A missing Chromium is the Operator's to fix, not the Scene's fault.
fn worth_retrying(error: &StepError) -> bool {
    !matches!(error, StepError::Render(RenderError::NoChrome))
}

async fn render_once(
    ctx: &StepContext<'_>,
    renderer: &Renderer,
    scene: &CodedScene,
    html_key: &str,
    (width, height): (u32, u32),
) -> Result<renderer::VideoRender, StepError> {
    let key = coded::clip_key(scene.id);
    let output = ctx.asset_path(&key);
    ctx.studio.assets.prepare(&output).await?;
    let live = Arc::clone(&ctx.studio.render_live);
    let (production, number) = (ctx.production.id, scene.number);
    live.start(production, number);
    let request = RenderRequest::new(ctx.asset_path(html_key), width, height)
        .with_assets(ctx.studio.scene_render_assets(scene.id.into()).await?)
        .with_progress(move |event| live.event(production, number, event));
    Ok(renderer.render(&request, &output).await?)
}

/// Stores the rendered clip, the Scene's ratio, and the Production's ratio
/// over every Scene rendered so far.
async fn record_clip(
    ctx: &StepContext<'_>,
    scene: &CodedScene,
    made: &renderer::VideoRender,
    downgraded: bool,
) -> Result<(), StepError> {
    let key = coded::clip_key(scene.id);
    let mut tx = ctx.begin().await?;
    ctx.record_asset(&mut tx, &key, AssetKind::Working).await?;
    sqlx::query(
        "UPDATE scenes SET coded_clip_asset = $2, render_ratio = $3, \
         title_card = title_card OR $4 WHERE id = $1",
    )
    .bind(scene.id)
    .bind(&key)
    .bind(made.render_ratio)
    .bind(downgraded)
    .execute(&mut *tx)
    .await?;
    // The Production's ratio: the render time of its Scenes over their
    // duration (a Scene's render time is its ratio times its duration).
    sqlx::query(
        "UPDATE productions SET render_ratio = ( \
             SELECT SUM(render_ratio * duration_ms) / NULLIF(SUM(duration_ms), 0) \
             FROM scenes WHERE production_id = $1 AND render_ratio IS NOT NULL) \
         WHERE id = $1",
    )
    .bind(ctx.production.id.get())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The Scene's Coded Scene is replaced by a Title Card of its Brief's
/// words, and the Scene is flagged.
async fn downgrade(
    ctx: &StepContext<'_>,
    scene: &CodedScene,
    html_key: &str,
    reason: &str,
) -> Result<(), StepError> {
    let look = &ctx.production.niche.style.coded_look;
    let mut fill = match &scene.brief {
        Some(brief) => brief.fill(scene.seconds),
        None => renderer::templates::SceneFill {
            blocks: vec![format!("Scene {}", scene.number)],
            camera: renderer::templates::CameraMove::Still,
            parts: Vec::new(),
            duration: scene.seconds,
            character: None,
        },
    };
    fill.parts.clear();
    fill.character = None;
    let html = scene_html(Template::TitleCard, &fill, look);
    let mut tx = ctx.begin().await?;
    ctx.store_asset(&mut tx, html_key, AssetKind::Working, html.as_bytes())
        .await?;
    sqlx::query(
        "UPDATE scenes SET title_card = true, coded_state = 'title_card', coded_note = $2 \
         WHERE id = $1",
    )
    .bind(scene.id)
    .bind(format!("Render gagal 2×: {reason}"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ratio_above_ten_drops_to_720_and_anything_else_stays_1080() {
        assert_eq!(short_side_for(None), 1080);
        assert_eq!(short_side_for(Some(5.8)), 1080);
        assert_eq!(short_side_for(Some(10.0)), 1080);
        assert_eq!(short_side_for(Some(10.01)), 720);
        assert_eq!(short_side_for(Some(25.0)), 720);
    }
}
