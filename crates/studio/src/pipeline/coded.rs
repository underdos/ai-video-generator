//! The steps of a coded Niche's Production (spec #75, ADR-0009), where they
//! differ from a generated one's:
//!
//! - **Storyboard** ([`storyboard`]): one Scene Brief per Scene instead of
//!   stills, and no Character References. The Briefs are stored on the
//!   Scenes; the gate shows them.
//! - **Visuals** ([`visuals`]): the style module of the Niche's Coded Look,
//!   then per Scene its Coded Scene (as long as the Scene's audio, ADR-0004:
//!   written by Claude from the Brief, checked and fixed, or Downgraded to a
//!   Title Card, see [`coded_scene`]; a Dry Run starts from a Scene Kit
//!   template) and a 480p preview.
//! - **Render** ([`render`](super::render)): every Scene at the chosen
//!   resolution, with a retry and the Title Card downgrade.
//!
//! Files are Working Files under the Production's `coded/` folder:
//! `style.js`, and per Scene `scene-<id>.html`, `scene-<id>.preview.mp4` and
//! `scene-<id>.mp4`, recorded on the Scene row (`coded_asset`,
//! `coded_preview_asset`, `coded_clip_asset`). Each is made once: a step run
//! again skips what is recorded. Nothing here calls a paid provider.

use providers::{Billed, Capability};
use renderer::{PageReport, RenderRequest, Renderer};
use sqlx::Row;

use super::coded_scene;
use super::gates::{self, Gate};
use super::{StepContext, StepError, StepOutcome};
use crate::coded_scenes::CodedSceneState;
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

pub(super) fn clip_key(id: i64) -> String {
    format!("coded/scene-{id}.mp4")
}

impl Studio {
    /// The renderer of Coded Scenes: the one set with
    /// [`Studio::with_renderer`], else the Chromium `CHROME_BIN` names.
    pub(super) fn renderer(&self) -> Result<Renderer, StepError> {
        match &self.renderer {
            Some(renderer) => Ok(renderer.clone()),
            None => Ok(Renderer::from_env()?),
        }
    }
}

pub(super) fn internal(message: impl Into<String>) -> StepError {
    StepError::Studio(Error::Internal(message.into()))
}

/// The Story as the Brief writers read it: the Story's title and every
/// Scene in order, with its voiced length.
async fn story_scenes(
    ctx: &StepContext<'_>,
) -> Result<(String, Vec<(i64, StoryScene)>), StepError> {
    let production = ctx.production.id.get();
    let title: String = sqlx::query_scalar("SELECT title FROM stories WHERE production_id = $1")
        .bind(production)
        .fetch_one(ctx.pool())
        .await?;
    let rows = sqlx::query(
        "SELECT id, title, visual_description, duration_ms FROM scenes \
         WHERE production_id = $1 ORDER BY position",
    )
    .bind(production)
    .fetch_all(ctx.pool())
    .await?;
    let mut scenes = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: i64 = row.try_get("id")?;
        let lines =
            sqlx::query("SELECT character, text FROM lines WHERE scene_id = $1 ORDER BY position")
                .bind(id)
                .fetch_all(ctx.pool())
                .await?;
        let duration_ms: Option<i32> = row.try_get("duration_ms")?;
        scenes.push((
            id,
            StoryScene {
                title: row.try_get("title")?,
                duration_ms: u32::try_from(duration_ms.unwrap_or(0)).unwrap_or(0),
                visual_description: row.try_get("visual_description")?,
                lines: lines
                    .iter()
                    .map(|line| Ok((line.try_get("character")?, line.try_get("text")?)))
                    .collect::<Result<_, sqlx::Error>>()?,
            },
        ));
    }
    Ok((title, scenes))
}

/// A Brief for every Scene of `story`: from the Story alone in a Dry Run,
/// else written by the language model Penulisan names, in one call (and so
/// paid for, to be charged by the caller).
async fn new_briefs(
    ctx: &StepContext<'_>,
    title: &str,
    story: &[StoryScene],
) -> Result<(Vec<SceneBrief>, Option<Billed<()>>), StepError> {
    let look = &ctx.production.niche.style.coded_look;
    if ctx.production.dry_run {
        return Ok((scene_brief::dry_run_briefs(story, look), None));
    }
    let settings = &ctx.production.niche.settings;
    let request = scene_brief::briefs_request(
        &ctx.production.idea,
        title,
        settings.language.code(),
        &settings.avoid_list,
        story,
        look,
        ctx.studio.brief_assets(ctx.production.niche.id).await?,
    );
    let billed = ctx
        .paid_writer()
        .await?
        .writer
        .write_scene_briefs(&request)
        .await?;
    let briefs = scene_brief::from_drafts(&billed.value, look);
    Ok((briefs, Some(billed.map(|_| ()))))
}

/// Storyboard, for a coded Niche: writes the Scene Briefs (Claude writes
/// them all in one call; a Dry Run builds them from the Story), mixes each
/// Scene's voices, and ends at the Storyboard Gate.
pub(super) async fn storyboard(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let written: Vec<bool> = sqlx::query_scalar(
        "SELECT brief IS NOT NULL FROM scenes WHERE production_id = $1 ORDER BY position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    if written.iter().any(|written| !written) {
        let (title, story) = story_scenes(ctx).await?;
        let scenes: Vec<StoryScene> = story.iter().map(|(_, scene)| scene.clone()).collect();
        let (briefs, billed) = new_briefs(ctx, &title, &scenes).await?;
        let mut tx = ctx.begin().await?;
        for ((id, _), brief) in story.iter().zip(&briefs) {
            // A Brief the Operator edited is never overwritten.
            sqlx::query("UPDATE scenes SET brief = $2 WHERE id = $1 AND brief IS NULL")
                .bind(id)
                .bind(sqlx::types::Json(brief))
                .execute(&mut *tx)
                .await?;
        }
        if let Some(billed) = &billed {
            ctx.charge(&mut tx, Capability::Writing, billed, "Scene Brief")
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
        format!("{} Scene Brief", written.len()),
    )
    .await
}

/// The Operator asked for every Scene Brief to be written again: writes
/// them all anew, replacing the old ones (the Operator's edits too), and
/// ends the wait at the Storyboard Gate. Does nothing when the rewrite was
/// asked for no longer.
pub(super) async fn rewrite_briefs(ctx: &StepContext<'_>) -> Result<(), StepError> {
    let asked: bool = sqlx::query_scalar("SELECT briefs_rewriting FROM productions WHERE id = $1")
        .bind(ctx.production.id.get())
        .fetch_one(ctx.pool())
        .await?;
    if !asked {
        return Ok(());
    }
    let (title, story) = story_scenes(ctx).await?;
    let scenes: Vec<StoryScene> = story.iter().map(|(_, scene)| scene.clone()).collect();
    let (briefs, billed) = new_briefs(ctx, &title, &scenes).await?;
    let mut tx = ctx.begin().await?;
    for ((id, _), brief) in story.iter().zip(&briefs) {
        sqlx::query("UPDATE scenes SET brief = $2 WHERE id = $1")
            .bind(id)
            .bind(sqlx::types::Json(brief))
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE productions SET briefs_rewriting = false, briefs_error = NULL WHERE id = $1",
    )
    .bind(ctx.production.id.get())
    .execute(&mut *tx)
    .await?;
    if let Some(billed) = &billed {
        ctx.charge(
            &mut tx,
            Capability::Writing,
            billed,
            "Scene Brief · tulis ulang",
        )
        .await?;
    }
    tx.commit().await?;
    ctx.log(format!("{} Scene Brief ditulis ulang", briefs.len()))
        .await?;
    Ok(())
}

/// Gives up writing the Briefs again: the old Briefs stay, and the
/// Production records why. Returns the activity log note.
pub(super) async fn give_up_rewrite(
    tx: &mut sqlx::PgConnection,
    production: crate::ProductionId,
    message: &str,
) -> Result<String, sqlx::Error> {
    sqlx::query("UPDATE productions SET briefs_rewriting = false, briefs_error = $2 WHERE id = $1")
        .bind(production.get())
        .bind(message)
        .execute(tx)
        .await?;
    Ok(format!("Scene Brief gagal ditulis ulang: {message}"))
}

/// A Scene of a coded Production, as Visuals and Render need it.
pub(super) struct CodedScene {
    pub(super) id: i64,
    pub(super) number: u32,
    pub(super) seconds: f64,
    pub(super) brief: Option<SceneBrief>,
    pub(super) html: Option<String>,
    pub(super) preview: Option<String>,
    pub(super) clip: Option<String>,
    pub(super) state: CodedSceneState,
    pub(super) fixes: u32,
}

pub(super) async fn coded_scenes(ctx: &StepContext<'_>) -> Result<Vec<CodedScene>, StepError> {
    let rows = sqlx::query(
        "SELECT id, position, duration_ms, brief, coded_asset, coded_preview_asset, \
         coded_clip_asset, coded_state, coded_fixes FROM scenes WHERE production_id = $1 ORDER BY position",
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
                state: CodedSceneState::from_slug(
                    row.try_get::<Option<String>, _>("coded_state")?.as_deref(),
                ),
                fixes: u32::try_from(row.try_get::<i32, _>("coded_fixes")?).unwrap_or(0),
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
        // The Operator's change to the Scene, waiting for a reopened
        // Production's Visuals step (at the gate a job makes it).
        let revision = coded_scene::pending(ctx, scene.id).await?;
        match &revision {
            Some(revision) => {
                coded_scene::apply_revision(ctx, &renderer, scene, (width, height), revision)
                    .await?;
            }
            None => {
                coded_scene::make(ctx, &renderer, scene, (width, height)).await?;
            }
        }
        if scene.preview.is_some() && revision.is_none() {
            continue;
        }
        render_preview(ctx, &renderer, scene, (width, height)).await?;
        if let Some(revision) = &revision {
            coded_scene::finish(ctx, scene, revision).await?;
        }
    }
    let detail = format!("{} Coded Scene", scenes.len());
    ctx.log(format!("{detail} siap")).await?;
    gates::review(ctx, Gate::CodedScenes, detail).await
}

/// Makes the 480p preview of the Scene's Coded Scene (always: the file and
/// its record are replaced).
async fn render_preview(
    ctx: &StepContext<'_>,
    renderer: &Renderer,
    scene: &CodedScene,
    (width, height): (u32, u32),
) -> Result<(), StepError> {
    let key = preview_key(scene.id);
    let output = ctx.asset_path(&key);
    ctx.studio.assets.prepare(&output).await?;
    let request = RenderRequest::new(ctx.asset_path(&scene_key(scene.id)), width, height)
        .with_assets(ctx.studio.scene_render_assets(scene.id.into()).await?);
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
    Ok(())
}

/// The Operator's change to Scene `scene_id` (a job at the Coded Scenes
/// gate): made, its preview made again, and recorded in the Scene's history.
/// Does nothing when no change is pending any more.
pub(super) async fn revise(ctx: &StepContext<'_>, scene_id: i64) -> Result<(), StepError> {
    let scenes = coded_scenes(ctx).await?;
    let (Some(scene), Some(revision)) = (
        scenes.iter().find(|scene| scene.id == scene_id),
        coded_scene::pending(ctx, scene_id).await?,
    ) else {
        return Ok(());
    };
    let renderer = ctx.studio.renderer()?;
    ctx.at_scene(scene.number);
    let size = ctx.production.format.aspect_ratio.frame_size();
    coded_scene::apply_revision(ctx, &renderer, scene, size, &revision).await?;
    render_preview(ctx, &renderer, scene, size).await?;
    coded_scene::finish(ctx, scene, &revision).await
}

/// The change cannot be made: the Scene is put back, and its history says
/// why.
pub(super) async fn give_up_revision(
    ctx: &StepContext<'_>,
    scene_id: i64,
    message: &str,
) -> Result<(), StepError> {
    let scenes = coded_scenes(ctx).await?;
    if let (Some(scene), Some(revision)) = (
        scenes.iter().find(|scene| scene.id == scene_id),
        coded_scene::pending(ctx, scene_id).await?,
    ) {
        coded_scene::give_up(ctx, scene, &revision, message).await?;
    }
    Ok(())
}

/// Notes in the activity log what went wrong inside a Scene's page.
pub(super) async fn log_page_problems(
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
