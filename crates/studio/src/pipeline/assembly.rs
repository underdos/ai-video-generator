//! Step 7, assembly: the Compositor renders the Final Video from the
//! Scenes' visuals (Coded Scene clips and Motion Clips, trimmed or joined to the Scene's length
//! with their own audio discarded, and Animated Stills, each with its own
//! camera motion), the
//! voiced Lines at their places, the music ducked under them, the Sound
//! Effects at their moments (unless the Niche turned them off), and the
//! word-by-word Captions when the Niche has them on, at 1080p30 in the
//! Production's Format.

use std::time::Duration;

use compositor::{
    CaptionLine, CaptionWord, Captions, Motion, PlacedAudio, SceneVisual, Timeline, Visual,
};
use sqlx::Row;

use super::{FINAL_VIDEO, StepContext, StepError, StepOutcome, clock_time};
use crate::voicing::word_timings;
use crate::{AssetKind, CaptionStyle, Error};

/// Frame rate of every Final Video.
const FPS: u32 = 30;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let timeline = timeline(ctx).await?;
    let length = timeline.duration();
    if !ctx.has_asset(FINAL_VIDEO).await? {
        let output = ctx.asset_path(FINAL_VIDEO);
        ctx.studio.assets.prepare(&output).await?;
        ctx.studio.compositor.render(&timeline, &output).await?;
        let mut tx = ctx.begin().await?;
        ctx.record_asset(&mut tx, FINAL_VIDEO, AssetKind::Final)
            .await?;
        tx.commit().await?;
    }
    let detail = clock_time(i64::try_from(length.as_millis()).unwrap_or(i64::MAX));
    ctx.log(format!("Final Video digabung · {detail}")).await?;
    Ok(StepOutcome::Advance { detail })
}

async fn timeline(ctx: &StepContext<'_>) -> Result<Timeline, StepError> {
    let production = ctx.production.id.get();
    let missing = |what: &str| StepError::Studio(Error::Internal(format!("{what} is missing")));

    let scenes = sqlx::query(
        "SELECT id, still_asset, duration_ms, visual_kind, clip_assets, coded_clip_asset FROM scenes \
         WHERE production_id = $1 ORDER BY position",
    )
    .bind(production)
    .fetch_all(ctx.pool())
    .await?;
    let lines = sqlx::query(
        "SELECT l.scene_id, l.voice_asset, l.start_ms, l.words FROM lines l \
         JOIN scenes s ON s.id = l.scene_id WHERE s.production_id = $1 \
         ORDER BY s.position, l.position",
    )
    .bind(production)
    .fetch_all(ctx.pool())
    .await?;
    let music: Option<String> =
        sqlx::query_scalar("SELECT music_asset FROM stories WHERE production_id = $1")
            .bind(production)
            .fetch_optional(ctx.pool())
            .await?
            .flatten();

    let mut visuals = Vec::with_capacity(scenes.len());
    let mut voices = Vec::with_capacity(lines.len());
    let mut captions = Vec::with_capacity(lines.len());
    let mut scene_start = Duration::ZERO;
    for (index, scene) in scenes.iter().enumerate() {
        let id: i64 = scene.try_get("id")?;
        let duration_ms: i32 = scene
            .try_get::<Option<i32>, _>("duration_ms")?
            .ok_or_else(|| missing("a Scene's duration"))?;
        let duration = Duration::from_millis(u64::try_from(duration_ms).unwrap_or(0));
        for line in lines
            .iter()
            .filter(|line| line.get::<i64, _>("scene_id") == id)
        {
            let voice: String = line
                .try_get::<Option<String>, _>("voice_asset")?
                .ok_or_else(|| missing("a Line's voice"))?;
            let start_ms: i32 = line.try_get::<Option<i32>, _>("start_ms")?.unwrap_or(0);
            let start = scene_start + Duration::from_millis(u64::try_from(start_ms).unwrap_or(0));
            voices.push(PlacedAudio {
                path: ctx.asset_path(&voice),
                start,
            });
            let words: Option<serde_json::Value> = line.try_get("words")?;
            let words = words.as_ref().map(word_timings).unwrap_or_default();
            captions.push(CaptionLine {
                words: words
                    .into_iter()
                    .map(|word| CaptionWord {
                        text: word.word,
                        start: start + Duration::from_millis(u64::from(word.start_ms)),
                        end: start + Duration::from_millis(u64::from(word.end_ms)),
                    })
                    .collect(),
            });
        }
        let kind: String = scene.try_get("visual_kind")?;
        let clips: Vec<String> = scene.try_get("clip_assets")?;
        let coded: Option<String> = scene.try_get("coded_clip_asset")?;
        let visual = if let Some(clip) = coded {
            // A Coded Scene is a clip of exactly its Scene's length, with no
            // still; the Compositor treats it as any clip.
            Visual::MotionClip {
                clips: vec![ctx.asset_path(&clip)],
            }
        } else if kind == "motion_clip" {
            if clips.is_empty() {
                return Err(missing("a Motion Clip"));
            }
            Visual::MotionClip {
                clips: clips.iter().map(|key| ctx.asset_path(key)).collect(),
            }
        } else {
            let still: String = scene
                .try_get::<Option<String>, _>("still_asset")?
                .ok_or_else(|| missing("a Scene's still"))?;
            Visual::AnimatedStill {
                image: ctx.asset_path(&still),
                motion: Motion::for_scene(index),
            }
        };
        visuals.push(SceneVisual { visual, duration });
        scene_start += duration;
    }

    let mut sound_effects = Vec::new();
    if ctx.production.niche.sound_effects {
        let mut conn = ctx.pool().acquire().await?;
        for effect in crate::sound_effects::placed(&mut conn, ctx.production.id).await? {
            if let (Some(audio), Some(start)) = (effect.audio, effect.at) {
                sound_effects.push(PlacedAudio {
                    path: ctx.asset_path(&audio),
                    start,
                });
            }
        }
    }

    let (width, height) = ctx.production.format.aspect_ratio.frame_size();
    let style = &ctx.production.niche.style;
    Ok(Timeline {
        width,
        height,
        fps: FPS,
        scenes: visuals,
        voices,
        music: music.map(|key| ctx.asset_path(&key)),
        ducking: ctx.production.niche.music.ducking,
        sound_effects,
        captions: style.captions.then(|| Captions {
            style: caption_style(ctx.production.caption_style.unwrap_or(style.caption_style)),
            lines: captions,
        }),
    })
}

fn caption_style(style: CaptionStyle) -> compositor::CaptionStyle {
    match style {
        CaptionStyle::BoldPop => compositor::CaptionStyle::BoldPop,
        CaptionStyle::Minimal => compositor::CaptionStyle::Minimal,
        CaptionStyle::Karaoke => compositor::CaptionStyle::Karaoke,
    }
}
