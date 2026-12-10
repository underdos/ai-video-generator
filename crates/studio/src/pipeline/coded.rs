//! The steps of a coded Niche's Production (spec #75, ADR-0009), where they
//! differ from a generated one's:
//!
//! - **Storyboard** ([`storyboard`]): one Scene Brief per Scene instead of
//!   stills, and no Character References. The Briefs are stored on the
//!   Scenes; the gate shows them.
//! - **Visuals** ([`visuals`]): the style module of the Niche's Coded Look,
//!   then per Scene its Coded Scene (a Scene Kit template filled from the
//!   Brief, as long as the Scene's audio, ADR-0004) and a 480p preview.
//! - **Render** ([`render`]): every Scene at the Format's full resolution.
//!
//! Files are Working Files under the Production's `coded/` folder:
//! `style.js`, and per Scene `scene-<id>.html`, `scene-<id>.preview.mp4` and
//! `scene-<id>.mp4`, recorded on the Scene row (`coded_asset`,
//! `coded_preview_asset`, `coded_clip_asset`). Each is made once: a step run
//! again skips what is recorded. Nothing here calls a paid provider.

use renderer::templates::{Template, scene_html};
use renderer::{PageReport, RenderRequest, Renderer};
use sqlx::Row;

use super::gates::{self, Gate};
use super::{StepContext, StepError, StepOutcome};
use crate::scene_brief::{self, SceneBrief, StoryScene};
use crate::{AssetKind, Error, Studio};

/// Asset key of the style module every Scene of the Production imports.
pub(crate) const STYLE_MODULE: &str = "coded/style.js";

/// Asset key of Scene `id`'s Coded Scene HTML.
pub(crate) fn scene_key(id: i64) -> String {
    format!("coded/scene-{id}.html")
}

fn preview_key(id: i64) -> String {
    format!("coded/scene-{id}.preview.mp4")
}

fn clip_key(id: i64) -> String {
    format!("coded/scene-{id}.mp4")
}

impl Studio {
    /// The renderer of Coded Scenes: the one set with
    /// [`Studio::with_renderer`], else the Chromium `CHROME_BIN` names.
    fn renderer(&self) -> Result<Renderer, StepError> {
        match &self.renderer {
            Some(renderer) => Ok(renderer.clone()),
            None => Ok(Renderer::from_env()?),
        }
    }
}

fn internal(message: impl Into<String>) -> StepError {
    StepError::Studio(Error::Internal(message.into()))
}

/// Storyboard, for a coded Niche: writes the Scene Briefs (a
/// stand-in built from the Story; Claude writes them from ticket #80 on),
/// mixes each Scene's voices, and ends at the Storyboard Gate.
pub(super) async fn storyboard(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let scenes = sqlx::query(
        "SELECT id, visual_description, brief IS NOT NULL AS written FROM scenes \
         WHERE production_id = $1 ORDER BY position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    if scenes.iter().any(|scene| !scene.get::<bool, _>("written")) {
        let mut story = Vec::with_capacity(scenes.len());
        for scene in &scenes {
            let lines = sqlx::query(
                "SELECT character, text FROM lines WHERE scene_id = $1 ORDER BY position",
            )
            .bind(scene.try_get::<i64, _>("id")?)
            .fetch_all(ctx.pool())
            .await?;
            story.push(StoryScene {
                visual_description: scene.try_get("visual_description")?,
                lines: lines
                    .iter()
                    .map(|line| Ok((line.try_get("character")?, line.try_get("text")?)))
                    .collect::<Result<_, sqlx::Error>>()?,
            });
        }
        let briefs = scene_brief::dry_run_briefs(&story, &ctx.production.niche.style.coded_look);
        let mut tx = ctx.begin().await?;
        for (scene, brief) in scenes.iter().zip(&briefs) {
            // A Brief the Operator edited is never overwritten.
            sqlx::query("UPDATE scenes SET brief = $2 WHERE id = $1 AND brief IS NULL")
                .bind(scene.try_get::<i64, _>("id")?)
                .bind(sqlx::types::Json(brief))
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        ctx.log(format!("{} Scene Brief dibuat", briefs.len()))
            .await?;
    }
    super::storyboard::mix_scene_audio(ctx).await?;
    gates::review(
        ctx,
        Gate::Storyboard,
        format!("{} Scene Brief", scenes.len()),
    )
    .await
}

/// A Scene of a coded Production, as Visuals and Render need it.
struct CodedScene {
    id: i64,
    number: u32,
    seconds: f64,
    brief: Option<SceneBrief>,
    html: Option<String>,
    preview: Option<String>,
    clip: Option<String>,
}

async fn coded_scenes(ctx: &StepContext<'_>) -> Result<Vec<CodedScene>, StepError> {
    let rows = sqlx::query(
        "SELECT id, position, duration_ms, brief, coded_asset, coded_preview_asset, \
         coded_clip_asset FROM scenes WHERE production_id = $1 ORDER BY position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    rows.iter()
        .map(|row| {
            let duration_ms: Option<i32> = row.try_get("duration_ms")?;
            let brief: Option<sqlx::types::Json<SceneBrief>> = row.try_get("brief")?;
            Ok(CodedScene {
                id: row.try_get("id")?,
                number: u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0),
                seconds: f64::from(duration_ms.unwrap_or(0)) / 1000.0,
                brief: brief.map(|brief| brief.0),
                html: row.try_get("coded_asset")?,
                preview: row.try_get("coded_preview_asset")?,
                clip: row.try_get("coded_clip_asset")?,
            })
        })
        .collect()
}

/// Visuals, for a coded Niche: the style module, each Scene's Coded
/// Scene from a kit template, and a 480p preview of each.
pub(super) async fn visuals(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let look = &ctx.production.niche.style.coded_look;
    look.validate()
        .map_err(|error| internal(format!("the Coded Look is not usable: {error}")))?;
    if !ctx.has_asset(STYLE_MODULE).await? {
        let mut tx = ctx.begin().await?;
        ctx.store_asset(
            &mut tx,
            STYLE_MODULE,
            AssetKind::Working,
            renderer::look::style_module(look).as_bytes(),
        )
        .await?;
        tx.commit().await?;
    }

    let renderer = ctx.studio.renderer()?;
    let (width, height) = ctx.production.format.aspect_ratio.frame_size();
    let scenes = coded_scenes(ctx).await?;
    for scene in &scenes {
        ctx.at_scene(scene.number);
        let html_key = match &scene.html {
            Some(key) => key.clone(),
            None => {
                let brief = scene.brief.as_ref().ok_or_else(|| {
                    internal(format!("Scene {} has no Scene Brief", scene.number))
                })?;
                let fill = brief.fill(scene.seconds);
                let html = scene_html(Template::pick(&fill), &fill, look);
                let key = scene_key(scene.id);
                let mut tx = ctx.begin().await?;
                ctx.store_asset(&mut tx, &key, AssetKind::Working, html.as_bytes())
                    .await?;
                sqlx::query("UPDATE scenes SET coded_asset = $2 WHERE id = $1")
                    .bind(scene.id)
                    .bind(&key)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                key
            }
        };
        if scene.preview.is_some() {
            continue;
        }
        let key = preview_key(scene.id);
        let output = ctx.asset_path(&key);
        ctx.studio.assets.prepare(&output).await?;
        let request = RenderRequest::new(ctx.asset_path(&html_key), width, height);
        let made = renderer.preview(&request, &output).await?;
        let mut tx = ctx.begin().await?;
        ctx.record_asset(&mut tx, &key, AssetKind::Working).await?;
        sqlx::query("UPDATE scenes SET coded_preview_asset = $2 WHERE id = $1")
            .bind(scene.id)
            .bind(&key)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        log_page_problems(ctx, scene.number, &made.report).await?;
        ctx.log(format!(
            "Scene {} · Coded Scene dibuat, pratinjau 480p",
            scene.number
        ))
        .await?;
    }
    let detail = format!("{} Coded Scene", scenes.len());
    ctx.log(format!("{detail} siap")).await?;
    gates::review(ctx, Gate::CodedScenes, detail).await
}

/// Render, for a coded Niche: each Scene at the Format's full
/// resolution (1080 px on the short side, 30 fps).
pub(super) async fn render(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let renderer = ctx.studio.renderer()?;
    let (width, height) = ctx.production.format.aspect_ratio.frame_size();
    let scenes = coded_scenes(ctx).await?;
    for scene in &scenes {
        ctx.at_scene(scene.number);
        if scene.clip.is_some() {
            continue;
        }
        let html_key = scene
            .html
            .as_ref()
            .ok_or_else(|| internal(format!("Scene {} has no Coded Scene", scene.number)))?;
        let key = clip_key(scene.id);
        let output = ctx.asset_path(&key);
        ctx.studio.assets.prepare(&output).await?;
        let request = RenderRequest::new(ctx.asset_path(html_key), width, height);
        let made = renderer.render(&request, &output).await?;
        let mut tx = ctx.begin().await?;
        ctx.record_asset(&mut tx, &key, AssetKind::Working).await?;
        sqlx::query("UPDATE scenes SET coded_clip_asset = $2 WHERE id = $1")
            .bind(scene.id)
            .bind(&key)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        log_page_problems(ctx, scene.number, &made.report).await?;
        ctx.log(format!(
            "Scene {} · render {width}×{height} selesai ({:.1}× durasi)",
            scene.number, made.render_ratio
        ))
        .await?;
    }
    let detail = format!("{} Scene dirender", scenes.len());
    Ok(StepOutcome::Advance { detail })
}

/// Notes in the activity log what went wrong inside a Scene's page.
async fn log_page_problems(
    ctx: &StepContext<'_>,
    number: u32,
    report: &PageReport,
) -> Result<(), StepError> {
    for message in &report.page_errors {
        ctx.log(format!("Scene {number} · galat di halaman: {message}"))
            .await?;
    }
    for url in &report.blocked_requests {
        ctx.log(format!("Scene {number} · permintaan diblokir: {url}"))
            .await?;
    }
    Ok(())
}
