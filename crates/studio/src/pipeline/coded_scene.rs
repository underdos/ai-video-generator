//! One Coded Scene's loop in the Visuals step (spec #75, ADR-0009, US
//! 20-26): write its code from its Brief, then lint it, sample 3 frames,
//! have the Quality Check judge them, and when that fails send the reasons
//! back to Claude to fix the code, at most [`MAX_FIXES`] times. A Scene that
//! still fails is Downgraded to a Title Card (a Scene Kit template that
//! shows the Brief's words, no Claude call) and flagged.
//!
//! A Production makes at most [`CALLS_PER_SCENE`] x its Scenes automatic
//! Claude calls (writing, fixing, Quality Checks; a call that failed counts,
//! one the usage limit turned away does not), so one bad video cannot eat
//! the subscription: past that, the Scene at hand and every Scene after it
//! become Title Cards flagged "batas panggilan Claude" (US 27). The
//! Operator's revisions are not automatic and not counted (#87).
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

/// Automatic Claude calls a Production may make per Scene: the first code,
/// its Quality Check and two fixes with their checks.
pub const CALLS_PER_SCENE: u32 = 6;

/// What the Claude call limit says about the Production now.
struct CallBudget {
    used: u32,
    limit: u32,
}

impl CallBudget {
    /// The Production's calls so far against Scenes x [`CALLS_PER_SCENE`].
    /// A Dry Run never calls Claude, so it has no limit.
    async fn of(ctx: &StepContext<'_>) -> Result<Self, StepError> {
        let (used, scenes): (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(sum(coded_calls), 0)::BIGINT, count(*) FROM scenes \
             WHERE production_id = $1",
        )
        .bind(ctx.production.id.get())
        .fetch_one(ctx.pool())
        .await?;
        Ok(Self {
            used: u32::try_from(used).unwrap_or(u32::MAX),
            limit: if ctx.production.dry_run {
                u32::MAX
            } else {
                u32::try_from(scenes)
                    .unwrap_or(u32::MAX)
                    .saturating_mul(CALLS_PER_SCENE)
            },
        })
    }

    fn reached(&self) -> bool {
        self.used >= self.limit
    }

    fn note(&self) -> String {
        format!(
            "batas panggilan Claude: {} dari {} panggilan terpakai",
            self.used, self.limit
        )
    }
}

/// Counts a Claude call the Scene is about to make, before it is made.
async fn count_call(ctx: &StepContext<'_>, scene: &CodedScene) -> Result<(), StepError> {
    sqlx::query("UPDATE scenes SET coded_calls = coded_calls + 1 WHERE id = $1")
        .bind(scene.id)
        .execute(ctx.pool())
        .await?;
    Ok(())
}

/// Passes on the result of a counted Claude call. A call the usage limit
/// turned away used no quota, so it is not counted (it is made again after
/// the reset).
async fn settle_call<T>(
    ctx: &StepContext<'_>,
    scene: &CodedScene,
    result: Result<T, providers::ProviderError>,
) -> Result<T, StepError> {
    if let Err(error) = &result
        && error.usage_limit_until.is_some()
    {
        sqlx::query("UPDATE scenes SET coded_calls = coded_calls - 1 WHERE id = $1")
            .bind(scene.id)
            .execute(ctx.pool())
            .await?;
    }
    Ok(result?)
}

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
        ctx.studio.brief_assets(ctx.production.niche.id).await?,
    );
    let mut html = match &scene.html {
        Some(_) => Some(tokio::fs::read_to_string(ctx.asset_path(&key)).await?),
        None => None,
    };
    let mut fixes = scene.fixes;
    loop {
        let current = match html.take() {
            Some(html) => html,
            None => {
                let budget = CallBudget::of(ctx).await?;
                if budget.reached() {
                    downgrade(ctx, scene, brief, &key, &budget.note()).await?;
                    return Ok(key);
                }
                first_code(ctx, scene, brief, &ask, &key).await?
            }
        };
        if ctx.production.niche.style.quality_check.enabled {
            let budget = CallBudget::of(ctx).await?;
            if budget.reached() {
                downgrade(ctx, scene, brief, &key, &budget.note()).await?;
                return Ok(key);
            }
        }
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
            let note = format!("Gagal diperiksa setelah {fixes} perbaikan: {reason}");
            downgrade(ctx, scene, brief, &key, &note).await?;
            return Ok(key);
        }
        let budget = CallBudget::of(ctx).await?;
        if budget.reached() {
            let note = format!("{}. Pemeriksaan terakhir: {reason}", budget.note());
            downgrade(ctx, scene, brief, &key, &note).await?;
            return Ok(key);
        }
        set_state(ctx, scene, CodedSceneState::Fixing).await?;
        let fix = SceneCodeFix {
            brief: ask.clone(),
            html: current,
            feedback: SceneFeedback::Defects(problems),
        };
        let billed = {
            let paid = ctx.paid(Provider::Anthropic).await?;
            count_call(ctx, scene).await?;
            settle_call(ctx, scene, paid.writer.fix_scene_code(&fix).await).await?
        };
        fixes += 1;
        let mut tx = ctx.begin().await?;
        ctx.charge(
            &mut tx,
            Capability::CodedScene,
            &billed,
            "Coded Scene · perbaiki",
        )
        .await?;
        store_html(ctx, &mut tx, scene, &key, &billed.value.html).await?;
        sqlx::query("UPDATE scenes SET coded_fixes = $2, coded_state = 'checking' WHERE id = $1")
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
    let billed = {
        let paid = ctx.paid(Provider::Anthropic).await?;
        count_call(ctx, scene).await?;
        settle_call(ctx, scene, paid.writer.write_scene_code(ask).await).await?
    };
    let mut tx = ctx.begin().await?;
    ctx.charge(
        &mut tx,
        Capability::CodedScene,
        &billed,
        "Coded Scene · tulis",
    )
    .await?;
    store_html(ctx, &mut tx, scene, key, &billed.value.html).await?;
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
    let request = RenderRequest::new(ctx.asset_path(key), width, height)
        .with_assets(ctx.studio.scene_render_assets(scene.id.into()).await?);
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
        let billed = {
            let paid = ctx.paid_quality().await?;
            count_call(ctx, scene).await?;
            settle_call(ctx, scene, paid.quality.check(&request).await).await?
        };
        let mut tx = ctx.begin().await?;
        ctx.charge(
            &mut tx,
            Capability::CodedScene,
            &billed,
            "Coded Scene · Quality Check",
        )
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
    note: &str,
) -> Result<(), StepError> {
    let look = &ctx.production.niche.style.coded_look;
    let html = scene_html(Template::TitleCard, &brief.fill(scene.seconds), look);
    let mut tx = ctx.begin().await?;
    store_html(ctx, &mut tx, scene, key, &html).await?;
    sqlx::query(
        "UPDATE scenes SET coded_state = 'title_card', coded_note = $2, title_card = true \
         WHERE id = $1",
    )
    .bind(scene.id)
    .bind(note)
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
    // The assets the code names: what the renderer serves it and what the
    // delete warning reads.
    ctx.studio
        .record_scene_assets(&mut *tx, scene.id.into(), ctx.production.niche.id, html)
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
