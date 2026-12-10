//! Step 5, visuals: the Video Budget estimate, Downgrade, and every Motion
//! Clip (spec #1, US 60, 62, 65, 66, 70, 72).
//!
//! The visuals are planned once, at the end of the Storyboard step
//! ([`plan`]): every Scene is planned as a Motion Clip on the Niche's video
//! model (none without one), the estimate (what the Production spent plus
//! what the Motion Clips and the Background Music will cost) is checked
//! against the Video Budget,
//! and over it the least important Scenes are Downgraded to Animated
//! Stills. The Storyboard Gate shows the plan and lets the Operator switch
//! a Scene's visual kind.
//!
//! This step runs the estimate again before any Motion Clip is made
//! (Scenes the Operator chose go last), then makes each Motion Clip from
//! its Scene's still: as many clips as the Scene's voiced length needs,
//! each starting where the last one ended. Each clip is stored and paid
//! for in one transaction, so a retried step continues where it stopped.
//! Animated Stills cost nothing here; the Compositor makes them at
//! assembly.
//!
//! With the Niche's Quality Check on, each Scene is made and checked in
//! turn (`pipeline::quality`, US 73–75): a failing Motion Clip is made again
//! or Downgraded, and a failing Animated Still ends the step in a pause for
//! the Operator ([`StepOutcome::QualityPause`]).
//!
//! When even Downgrading everything leaves the estimate over the Video
//! Budget, the step ends in a budget decision pause
//! ([`StepOutcome::BudgetPause`], US 67) instead, even under Autopilot; the
//! Operator answers it with `Studio::decide_budget`. The Storyboard step's
//! plan is not recorded then, so it is planned afresh when the step runs
//! again.

use std::time::Duration;

use providers::video::{VideoGenerator, VideoRequest};
use providers::{Capability, Cost, Media};
use sqlx::{PgConnection, Row};

use super::{StepContext, StepError, StepOutcome};
use crate::storyboard_gate::VisualKind;
use crate::{AssetKind, Error, Niche, ProductionId, StoryBeat};

/// A Scene as the Video Budget sees it.
#[derive(Debug, Clone)]
pub(crate) struct PlannedScene {
    pub id: i64,
    /// 1-based, in Story order.
    pub number: u32,
    pub kind: VisualKind,
    pub duration: Duration,
    pub visual_description: String,
    /// The Story Template beat the Scene plays.
    pub beat: Option<String>,
    /// The Operator chose its visual kind at the Storyboard Gate.
    pub chosen: bool,
    pub still: Option<String>,
    /// Asset keys of the Motion Clip files made so far.
    pub clips: Vec<String>,
    /// Its Quality Check's outcome, once there is one (`passed`,
    /// `downgraded`, `failed`, `accepted`).
    pub quality_status: Option<String>,
    /// Failed Quality Checks of its Motion Clip.
    pub quality_attempts: u32,
    /// The Operator asked for its still to be made again.
    pub still_regenerating: bool,
}

/// The Scenes of `production`, in Story order.
pub(crate) async fn planned_scenes(
    conn: &mut PgConnection,
    production: ProductionId,
) -> Result<Vec<PlannedScene>, Error> {
    let rows = sqlx::query(
        "SELECT id, position, visual_kind, duration_ms, visual_description, beat, \
         visual_kind_chosen, still_asset, clip_assets, quality_status, quality_attempts, \
         still_regenerating \
         FROM scenes WHERE production_id = $1 ORDER BY position",
    )
    .bind(production.get())
    .fetch_all(conn)
    .await?;
    rows.iter()
        .map(|row| {
            let kind: String = row.try_get("visual_kind")?;
            let duration_ms: Option<i32> = row.try_get("duration_ms")?;
            Ok(PlannedScene {
                id: row.try_get("id")?,
                number: u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0),
                kind: VisualKind::from_code(&kind)
                    .ok_or_else(|| Error::Internal(format!("unknown visual kind {kind:?}")))?,
                duration: Duration::from_millis(
                    u64::try_from(duration_ms.unwrap_or(0)).unwrap_or(0),
                ),
                visual_description: row.try_get("visual_description")?,
                beat: row.try_get("beat")?,
                chosen: row.try_get("visual_kind_chosen")?,
                still: row.try_get("still_asset")?,
                clips: row.try_get("clip_assets")?,
                quality_status: row.try_get("quality_status")?,
                quality_attempts: u32::try_from(row.try_get::<i32, _>("quality_attempts")?)
                    .unwrap_or(0),
                still_regenerating: row.try_get("still_regenerating")?,
            })
        })
        .collect()
}

/// The lengths of the clips a Scene of `duration` takes when one clip
/// plays at most `longest`: whole clips, then the rest.
pub(crate) fn clip_lengths(duration: Duration, longest: Duration) -> Vec<Duration> {
    let longest = longest.max(Duration::from_secs(1));
    let mut lengths = Vec::new();
    let mut left = duration.max(Duration::from_millis(1));
    while !left.is_zero() {
        let length = left.min(longest);
        lengths.push(length);
        left -= length;
    }
    lengths
}

/// What the clips of `scene` not made yet would cost on `model`.
pub(crate) fn motion_clip_cost(
    video: &dyn VideoGenerator,
    model: &str,
    scene: &PlannedScene,
) -> Cost {
    clip_lengths(scene.duration, video.longest_clip(model))
        .into_iter()
        .skip(scene.clips.len())
        .map(|length| video.quote(model, length))
        .sum()
}

/// How much a Scene carries the Story, for the Downgrade order: the Hook
/// (the first Scene) most, then the first Scene of the last required beat
/// (the payoff), then the first Scene of every other required beat, then
/// further Scenes of a beat, and Scenes of optional beats least.
fn importance(scene: &PlannedScene, scenes: &[PlannedScene], template: &[StoryBeat]) -> u8 {
    if scene.number == 1 {
        return 4;
    }
    let beat = scene
        .beat
        .as_deref()
        .and_then(|name| template.iter().find(|beat| beat.name == name));
    let Some(beat) = beat else {
        return 1;
    };
    if beat.optional {
        return 0;
    }
    let first_of_beat = scenes
        .iter()
        .find(|other| other.beat.as_deref() == Some(beat.name.as_str()))
        .is_some_and(|first| first.id == scene.id);
    if !first_of_beat {
        return 1;
    }
    let payoff = template.iter().rev().find(|beat| !beat.optional);
    if payoff.is_some_and(|payoff| payoff.name == beat.name) {
        3
    } else {
        2
    }
}

/// `candidates` (indexes into `scenes`), least important first: Scenes the
/// Operator chose last, then by [`importance`], later Scenes first.
fn downgrade_order(candidates: &mut [usize], scenes: &[PlannedScene], niche: &Niche) {
    let template = &niche.settings.story_template;
    candidates.sort_by_key(|&index| {
        let scene = &scenes[index];
        (
            scene.chosen,
            importance(scene, scenes, template),
            std::cmp::Reverse(scene.number),
        )
    });
}

/// `Scene 2 dan 4`, `Scene 1, 2, dan 4`.
fn scene_list(numbers: &[u32]) -> String {
    let numbers: Vec<String> = numbers.iter().map(u32::to_string).collect();
    match numbers.as_slice() {
        [] => String::new(),
        [one] => format!("Scene {one}"),
        [first, second] => format!("Scene {first} dan {second}"),
        [rest @ .., last] => format!("Scene {}, dan {last}", rest.join(", ")),
    }
}

/// What [`enforce_budget`] decided.
struct Enforced {
    /// The estimate before any Downgrade.
    first_estimate: Cost,
    /// The estimate after the Downgrade.
    estimate: Cost,
    /// The estimate fits the Video Budget.
    fits: bool,
}

/// Downgrades as many of the Motion Clip Scenes that have no clip yet as
/// the Video Budget needs, within `tx`.
async fn enforce_budget(
    ctx: &StepContext<'_>,
    tx: &mut PgConnection,
    scenes: &mut [PlannedScene],
    model: &str,
) -> Result<Enforced, StepError> {
    let video = ctx.providers().video.as_ref();
    let spent = ledger::production_total(tx, ctx.production.id.get()).await?;
    // The Background Music still to generate cannot be Downgraded.
    let music = super::music_quote(
        tx,
        ctx.providers(),
        ctx.production.id,
        ctx.production.niche.music.source,
    )
    .await?;
    let mut committed = spent + music;
    let mut candidates = Vec::new();
    for (index, scene) in scenes.iter().enumerate() {
        if scene.kind != VisualKind::MotionClip {
            continue;
        }
        if scene.clips.is_empty() {
            candidates.push(index);
        } else {
            committed += motion_clip_cost(video, model, scene);
        }
    }
    downgrade_order(&mut candidates, scenes, &ctx.production.niche);
    let planned: Vec<Cost> = candidates
        .iter()
        .map(|&index| motion_clip_cost(video, model, &scenes[index]))
        .collect();
    let estimate = committed + planned.iter().copied().sum::<Cost>();
    let budget = Cost::from(ctx.production.video_budget);
    let decision = ledger::downgrade(budget, committed, &planned);
    let kept: Cost = planned.iter().skip(decision.count).copied().sum();
    let mut downgraded: Vec<u32> = Vec::with_capacity(decision.count);
    for &index in candidates.iter().take(decision.count) {
        let scene = &mut scenes[index];
        sqlx::query(
            "UPDATE scenes SET visual_kind = 'animated_still', downgraded = true WHERE id = $1",
        )
        .bind(scene.id)
        .execute(&mut *tx)
        .await?;
        scene.kind = VisualKind::AnimatedStill;
        downgraded.push(scene.number);
    }
    downgraded.sort_unstable();
    if !downgraded.is_empty() {
        let message = format!(
            "{} di-Downgrade otomatis ke Animated Still: perkiraan {estimate} melebihi Video \
             Budget {}",
            scene_list(&downgraded),
            ctx.production.video_budget
        );
        super::log_event(tx, ctx.production.id, ctx.step, &message, ctx.now()).await?;
    }
    Ok(Enforced {
        first_estimate: estimate,
        estimate: committed + kept,
        fits: decision.fits,
    })
}

/// Plans the visuals of every Scene once, at the end of the Storyboard
/// step: Motion Clips on the Niche's video model, Downgraded as the Video
/// Budget needs. Does nothing once planned. Returns the estimate when even
/// every Scene Downgraded is over the Video Budget: the plan is then not
/// recorded, and the Production pauses for a budget decision.
pub(super) async fn plan(ctx: &StepContext<'_>) -> Result<Option<Cost>, StepError> {
    let mut tx = ctx.begin().await?;
    let planned: Option<i64> = sqlx::query_scalar(
        "SELECT first_estimate_micros FROM productions WHERE id = $1 FOR UPDATE",
    )
    .bind(ctx.production.id.get())
    .fetch_one(&mut *tx)
    .await?;
    if planned.is_some() {
        return Ok(None);
    }
    let estimate = match &ctx.production.niche.style.video_model {
        None => {
            sqlx::query(
                "UPDATE scenes SET visual_kind = 'animated_still' WHERE production_id = $1",
            )
            .bind(ctx.production.id.get())
            .execute(&mut *tx)
            .await?;
            ledger::production_total(&mut tx, ctx.production.id.get()).await?
        }
        Some(model) => {
            // Planned afresh: a plan left by a budget decision pause goes.
            sqlx::query(
                "UPDATE scenes SET visual_kind = 'motion_clip', downgraded = false, \
                 visual_kind_chosen = false WHERE production_id = $1",
            )
            .bind(ctx.production.id.get())
            .execute(&mut *tx)
            .await?;
            let mut scenes = planned_scenes(&mut tx, ctx.production.id).await?;
            let enforced = enforce_budget(ctx, &mut tx, &mut scenes, model).await?;
            if !enforced.fits {
                tx.commit().await?;
                return Ok(Some(enforced.estimate));
            }
            enforced.first_estimate
        }
    };
    sqlx::query("UPDATE productions SET first_estimate_micros = $2 WHERE id = $1")
        .bind(ctx.production.id.get())
        .bind(estimate.micros())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(None)
}

/// How many of the Production's Scenes are Downgraded: a budget decision
/// the Operator makes, even with the Storyboard Gate on Autopilot.
pub(super) async fn downgraded(ctx: &StepContext<'_>) -> Result<i64, StepError> {
    let count =
        sqlx::query_scalar("SELECT count(*) FROM scenes WHERE production_id = $1 AND downgraded")
            .bind(ctx.production.id.get())
            .fetch_one(ctx.pool())
            .await?;
    Ok(count)
}

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    if ctx.production.niche.style.visual_source.is_coded() {
        // Boxed: a Chromium render's future is large, and tests poll the
        // whole pipeline on a small stack.
        return Box::pin(super::coded::visuals(ctx)).await;
    }
    let model = ctx.production.niche.style.video_model.clone();
    let mut tx = ctx.begin().await?;
    let mut scenes = planned_scenes(&mut tx, ctx.production.id).await?;
    if let Some(model) = &model {
        let enforced = enforce_budget(ctx, &mut tx, &mut scenes, model).await?;
        if !enforced.fits {
            tx.commit().await?;
            return Ok(StepOutcome::BudgetPause {
                estimate: enforced.estimate,
            });
        }
    } else {
        // The Niche stopped making Motion Clips after the Storyboard Gate.
        sqlx::query(
            "UPDATE scenes SET visual_kind = 'animated_still' \
             WHERE production_id = $1 AND cardinality(clip_assets) = 0",
        )
        .bind(ctx.production.id.get())
        .execute(&mut *tx)
        .await?;
        for scene in &mut scenes {
            if scene.clips.is_empty() {
                scene.kind = VisualKind::AnimatedStill;
            }
        }
    }
    tx.commit().await?;

    let check = ctx.production.niche.style.quality_check;
    if check.enabled {
        // A reopen clears the Quality Check of each Scene it makes again;
        // Scenes checked before keep their verdict and their clips.
        for index in 0..scenes.len() {
            if let Some(scene) =
                super::quality::check_scene(ctx, &mut scenes, index, model.as_deref(), check)
                    .await?
            {
                return Ok(StepOutcome::QualityPause { scene });
            }
        }
    } else if let Some(model) = &model {
        for scene in scenes
            .iter()
            .filter(|scene| scene.kind == VisualKind::MotionClip)
        {
            if ctx.production.reopens > 0 && !scene.clips.is_empty() {
                // A reopened Production keeps the clips it has, even when an
                // edited Line made the Scene longer: the last frame holds.
                continue;
            }
            make_motion_clip(ctx, scene, model).await?;
        }
    }
    let motion = scenes
        .iter()
        .filter(|scene| scene.kind == VisualKind::MotionClip)
        .count();
    let stills = scenes.len() - motion;
    let detail = match (motion, stills) {
        (0, stills) => format!("{stills} Animated Still"),
        (motion, 0) => format!("{motion} Motion Clip"),
        (motion, stills) => format!("{motion} Motion Clip · {stills} Animated Still"),
    };
    ctx.log(format!("{detail} siap digabung")).await?;
    Ok(StepOutcome::Advance { detail })
}

/// Makes the clips of `scene` not made yet: the first from the Scene's
/// still, each next one from the last frame of the one before. Returns the
/// asset keys of all its clips, in playing order.
pub(super) async fn make_motion_clip(
    ctx: &StepContext<'_>,
    scene: &PlannedScene,
    model: &str,
) -> Result<Vec<String>, StepError> {
    ctx.at_scene(scene.number);
    let video = ctx.providers().video.as_ref();
    let lengths = clip_lengths(scene.duration, video.longest_clip(model));
    let count = lengths.len();
    let mut clips = scene.clips.clone();
    let (width, height) = ctx.production.format.aspect_ratio.frame_size();
    for (index, length) in lengths.into_iter().enumerate().skip(clips.len()) {
        let image = match clips.last() {
            None => {
                let still = scene.still.as_deref().ok_or_else(|| {
                    StepError::Studio(Error::Internal("a Scene's still is missing".into()))
                })?;
                Media {
                    bytes: tokio::fs::read(ctx.asset_path(still)).await?,
                    extension: image_extension(still),
                }
            }
            Some(previous) => {
                let frame = ctx.asset_path(&format!("scene-{}/clip-{index}-last.png", scene.id));
                ctx.studio
                    .compositor
                    .last_frame(&ctx.asset_path(previous), &frame)
                    .await?;
                let bytes = tokio::fs::read(&frame).await?;
                let _ = tokio::fs::remove_file(&frame).await;
                Media {
                    bytes,
                    extension: "png",
                }
            }
        };
        let request = VideoRequest {
            prompt: motion_prompt(&scene.visual_description, index > 0),
            style: ctx.production.niche.style.visual_style.prompt().to_owned(),
            model: model.to_owned(),
            image,
            duration: length,
            width,
            height,
        };
        let billed = ctx.paid_video().await?.video.generate(&request).await?;
        let key = format!(
            "scene-{}/clip-{}.{}",
            scene.id,
            index + 1,
            billed.value.extension
        );
        let mut tx = ctx.begin().await?;
        ctx.store_asset(&mut tx, &key, AssetKind::Working, &billed.value.bytes)
            .await?;
        let recorded = sqlx::query(
            "UPDATE scenes SET clip_assets = array_append(clip_assets, $2) \
             WHERE id = $1 AND cardinality(clip_assets) = $3",
        )
        .bind(scene.id)
        .bind(&key)
        .bind(i32::try_from(index).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if recorded == 0 {
            return Err(StepError::Studio(Error::Internal(format!(
                "Scene {}'s Motion Clip changed while it was being made",
                scene.number
            ))));
        }
        let part = if count > 1 {
            format!(" {}/{count}", index + 1)
        } else {
            String::new()
        };
        ctx.charge(
            &mut tx,
            Capability::Video,
            &billed,
            format!("Scene {} · Motion Clip{part}", scene.number),
        )
        .await?;
        tx.commit().await?;
        ctx.log(format!("Scene {} · Motion Clip{part} dibuat", scene.number))
            .await?;
        clips.push(key);
    }
    Ok(clips)
}

/// What the video model is asked for one clip of a Scene.
fn motion_prompt(visual_description: &str, continued: bool) -> String {
    let motion = if continued {
        "Lanjutkan adegan yang sama dengan mulus, gerakan kamera halus dan sinematik."
    } else {
        "Gerakan kamera halus dan sinematik, subjek bergerak alami."
    };
    format!("{visual_description}\n\n{motion}")
}

pub(super) fn image_extension(key: &str) -> &'static str {
    match key.rsplit('.').next() {
        Some("jpg" | "jpeg") => "jpg",
        Some("webp") => "webp",
        _ => "png",
    }
}
