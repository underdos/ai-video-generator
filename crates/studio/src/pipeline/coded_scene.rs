//! One Coded Scene's loop in the Visuals step (spec #75, ADR-0009, US
//! 20-26): write its code from its Brief, then lint it, sample 3 frames,
//! have the Quality Check judge them, and when that fails send the reasons
//! back to Claude to fix the code, at most [`MAX_FIXES`] times. A Scene that
//! still fails is Downgraded to a Title Card (a Scene Kit template that
//! shows the Brief's words, no Claude call) and flagged.
//!
//! The Scene's state, fix count, call count and reasons are on its row, so
//! the Production page follows the loop and a step run again resumes it:
//! the HTML on disk is the latest code, and a Scene that is `ready` or a
//! Title Card is left alone. In a Dry Run the first code is the Scene Kit
//! template (no Claude call); the checks run all the same, with the
//! stand-ins.

use providers::quality::{QualityRequest, QualitySubject};
use providers::writer::{SceneCodeBrief, SceneCodeFix, SceneFeedback};
use providers::{Billed, Capability, Media, Provider};
use renderer::templates::{Template, scene_html};
use renderer::{RenderError, RenderRequest, Renderer};

use super::coded::{CodedScene, scene_key};
use super::{StepContext, StepError};
use crate::coded_scenes::CodedSceneState;
use crate::scene_brief::{self, SceneBrief};
use crate::{AssetKind, Error};

/// How many times Claude fixes a Scene after a failed check.
pub(super) const MAX_FIXES: u32 = 2;

/// Writes, checks and fixes the Coded Scene `scene` until it is ready or a
/// Title Card; returns the key of its HTML.
pub(super) async fn make(
    ctx: &StepContext<'_>,
    renderer: &Renderer,
    scene: &CodedScene,
    size: (u32, u32),
) -> Result<String, StepError> {
    let key = scene_key(scene.id);
    if scene.html.is_some()
        && matches!(
            scene.state,
            CodedSceneState::Ready | CodedSceneState::TitleCard
        )
    {
        return Ok(key);
    }
    let brief = scene.brief.as_ref().ok_or_else(|| {
        StepError::Studio(Error::Internal(format!(
            "Scene {} has no Scene Brief",
            scene.number
        )))
    })?;
    let ask = scene_brief::code_request(
        brief,
        scene.seconds,
        size,
        ctx.production.niche.settings.language.code(),
        &ctx.production.niche.style.coded_look,
        Vec::new(),
    );
    let mut html = match &scene.html {
        Some(_) => Some(tokio::fs::read_to_string(ctx.asset_path(&key)).await?),
        None => None,
    };
    let mut fixes = scene.fixes;
    loop {
        let current = match html.take() {
            Some(html) => html,
            None => first_code(ctx, scene, brief, &ask, &key).await?,
        };
        set_state(ctx, scene, CodedSceneState::Checking).await?;
        let problems = check(ctx, renderer, scene, brief, &key, size).await?;
        if problems.is_empty() {
            set_state(ctx, scene, CodedSceneState::Ready).await?;
            ctx.log(format!(
                "Scene {} · Coded Scene lolos pemeriksaan",
                scene.number
            ))
            .await?;
            return Ok(key);
        }
        let reason = problems.join("; ");
        sqlx::query(
            "UPDATE scenes SET coded_reasons = array_append(coded_reasons, $2) WHERE id = $1",
        )
        .bind(scene.id)
        .bind(&reason)
        .execute(ctx.pool())
        .await?;
        ctx.log(format!(
            "Scene {} · gagal diperiksa: {reason}",
            scene.number
        ))
        .await?;
        if fixes >= MAX_FIXES {
            downgrade(ctx, scene, brief, &key, &reason, fixes).await?;
            return Ok(key);
        }
        set_state(ctx, scene, CodedSceneState::Fixing).await?;
        let fix = SceneCodeFix {
            brief: ask.clone(),
            html: current,
            feedback: SceneFeedback::Defects(problems),
        };
        let billed = ctx
            .paid(Provider::Anthropic)
            .await?
            .writer
            .fix_scene_code(&fix)
            .await?;
        fixes += 1;
        let mut tx = ctx.begin().await?;
        ctx.charge(
            &mut tx,
            Capability::Writing,
            &billed,
            "Coded Scene · perbaiki",
        )
        .await?;
        store_html(ctx, &mut tx, scene, &key, &billed.value.html).await?;
        sqlx::query(
            "UPDATE scenes SET coded_fixes = $2, coded_calls = coded_calls + 1, \
             coded_state = 'checking' WHERE id = $1",
        )
        .bind(scene.id)
        .bind(i32::try_from(fixes).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        ctx.log(format!(
            "Scene {} · diperbaiki ({fixes}/{MAX_FIXES})",
            scene.number
        ))
        .await?;
        html = Some(billed.value.html);
    }
}

/// The Scene's first code, stored: a Scene Kit template in a Dry Run, else
/// what Claude writes from the Brief.
async fn first_code(
    ctx: &StepContext<'_>,
    scene: &CodedScene,
    brief: &SceneBrief,
    ask: &SceneCodeBrief,
    key: &str,
) -> Result<String, StepError> {
    let look = &ctx.production.niche.style.coded_look;
    if ctx.production.dry_run {
        let fill = brief.fill(scene.seconds);
        let html = scene_html(Template::pick(&fill), &fill, look);
        let mut tx = ctx.begin().await?;
        store_html(ctx, &mut tx, scene, key, &html).await?;
        tx.commit().await?;
        return Ok(html);
    }
    set_state(ctx, scene, CodedSceneState::Writing).await?;
    let billed = ctx
        .paid(Provider::Anthropic)
        .await?
        .writer
        .write_scene_code(ask)
        .await?;
    let mut tx = ctx.begin().await?;
    ctx.charge(&mut tx, Capability::Writing, &billed, "Coded Scene · tulis")
        .await?;
    store_html(ctx, &mut tx, scene, key, &billed.value.html).await?;
    sqlx::query("UPDATE scenes SET coded_calls = coded_calls + 1 WHERE id = $1")
        .bind(scene.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    ctx.log(format!("Scene {} · kode ditulis Claude", scene.number))
        .await?;
    Ok(billed.value.html)
}

/// What is wrong with the Scene at `key`, for the fix loop; empty when it
/// passes. The code is linted, 3 frames are sampled, and the Quality Check
/// judges them with the page's errors and the lint's findings. A lint
/// finding, an error raised in the page, a Scene that does not render and a
/// failed verdict each fail the check.
async fn check(
    ctx: &StepContext<'_>,
    renderer: &Renderer,
    scene: &CodedScene,
    brief: &SceneBrief,
    key: &str,
    size: (u32, u32),
) -> Result<Vec<String>, StepError> {
    let html = tokio::fs::read_to_string(ctx.asset_path(key)).await?;
    let lint: Vec<String> = renderer::lint::lint(&html)
        .into_iter()
        .map(|finding| finding.message)
        .collect();
    let (width, height) = RenderRequest::new(ctx.asset_path(key), size.0, size.1).preview_size();
    let request = RenderRequest::new(ctx.asset_path(key), width, height);
    let samples = match renderer.samples(&request).await {
        Ok(samples) => samples,
        // The Scene itself is broken: Claude gets the reason, and the
        // vision model nothing to look at.
        Err(
            error @ (RenderError::SceneNotReady(_)
            | RenderError::TimedOut(_)
            | RenderError::Browser(_)),
        ) => {
            let mut problems = lint;
            problems.push(format!("Scene tidak bisa dirender: {error}"));
            return Ok(problems);
        }
        Err(error) => return Err(error.into()),
    };
    let mut page_errors = samples.report.page_errors.clone();
    page_errors.extend(
        samples
            .report
            .blocked_requests
            .iter()
            .map(|url| format!("permintaan ke {url} ditolak")),
    );
    let mut problems = lint.clone();
    problems.extend(
        page_errors
            .iter()
            .map(|error| format!("galat halaman: {error}")),
    );
    if ctx.production.niche.style.quality_check.enabled {
        let request = QualityRequest {
            subject: QualitySubject::CodedScene { page_errors, lint },
            visual_description: scene_brief::quality_description(brief),
            style: scene_brief::look_description(&ctx.production.niche.style.coded_look),
            frames: samples
                .frames
                .into_iter()
                .map(|frame| Media {
                    bytes: frame.jpeg,
                    extension: "jpg",
                })
                .collect(),
        };
        let billed = ctx.paid_quality().await?.quality.check(&request).await?;
        let mut tx = ctx.begin().await?;
        ctx.charge(
            &mut tx,
            Capability::Quality,
            &billed,
            "Coded Scene · Quality Check",
        )
        .await?;
        sqlx::query("UPDATE scenes SET coded_calls = coded_calls + 1 WHERE id = $1")
            .bind(scene.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let Billed { value: verdict, .. } = billed;
        if !verdict.passed {
            problems.extend(if verdict.defects.is_empty() {
                vec![verdict.summary]
            } else {
                verdict.defects
            });
        }
    }
    Ok(problems)
}

/// Replaces the Scene's code by a Title Card of its Brief's words, flagged
/// with the reason.
async fn downgrade(
    ctx: &StepContext<'_>,
    scene: &CodedScene,
    brief: &SceneBrief,
    key: &str,
    reason: &str,
    fixes: u32,
) -> Result<(), StepError> {
    let look = &ctx.production.niche.style.coded_look;
    let html = scene_html(Template::TitleCard, &brief.fill(scene.seconds), look);
    let note = format!("Gagal diperiksa setelah {fixes} perbaikan: {reason}");
    let mut tx = ctx.begin().await?;
    store_html(ctx, &mut tx, scene, key, &html).await?;
    sqlx::query(
        "UPDATE scenes SET coded_state = 'title_card', coded_note = $2, title_card = true \
         WHERE id = $1",
    )
    .bind(scene.id)
    .bind(&note)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    ctx.log(format!("Scene {} · jadi Title Card: {note}", scene.number))
        .await?;
    Ok(())
}

/// Writes the Scene's HTML as its asset `key` and points the Scene at it.
async fn store_html(
    ctx: &StepContext<'_>,
    tx: &mut sqlx::PgConnection,
    scene: &CodedScene,
    key: &str,
    html: &str,
) -> Result<(), StepError> {
    ctx.store_asset(tx, key, AssetKind::Working, html.as_bytes())
        .await?;
    sqlx::query("UPDATE scenes SET coded_asset = $2 WHERE id = $1")
        .bind(scene.id)
        .bind(key)
        .execute(&mut *tx)
        .await?;
    Ok(())
}

async fn set_state(
    ctx: &StepContext<'_>,
    scene: &CodedScene,
    state: CodedSceneState,
) -> Result<(), StepError> {
    sqlx::query("UPDATE scenes SET coded_state = $2 WHERE id = $1")
        .bind(scene.id)
        .bind(state.slug())
        .execute(ctx.pool())
        .await?;
    Ok(())
}
