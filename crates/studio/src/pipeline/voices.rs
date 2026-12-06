//! Step 3, voicing: every Line is voiced with its speaker's voice (the
//! Niche's Narrator, a Recurring Character's Niche voice, or the voice a new
//! Character was given; see `cast.rs`), then
//! each Scene's duration is set from its voiced Lines (audio-first
//! timeline, ADR-0004). When the voiced total misses the Format's duration
//! by more than ±10%, the writer trims or extends the Story and only the
//! Lines it changed are voiced again (the duration-fit loop, US 55).
//! Recorded Lines already have their take from the Recording Gate and are
//! never voiced here; with any of them the Story is not fitted (ADR-0004):
//! the Operator saw the total at the gate and decided.

use providers::speech::SpeechRequest;
use providers::voices::VoiceId;
use providers::writer::{FitBrief, LineDraft, SceneDraft, StoryDraft, delivery_note};
use providers::{Capability, ProviderError};
use sqlx::{PgConnection, Row};

use super::{StepContext, StepError, StepOutcome, clock_time};
use crate::{AssetKind, cast};

/// Silence after each Line before the next one starts.
const LINE_GAP_MS: i32 = 150;

/// How many times the Story is fitted to its duration before voicing
/// accepts whatever length it has.
const MAX_FITS: i32 = 2;

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    let target_ms = i64::from(ctx.production.format.duration_seconds) * 1000;
    let mut conn = ctx.pool().acquire().await?;
    let recorded = !crate::recording_gate::recorded_line_ids(
        &mut conn,
        ctx.production.id,
        &ctx.production.niche,
    )
    .await?
    .is_empty();
    drop(conn);
    loop {
        let lines = voice_lines(ctx).await?;
        let total_ms = fit_scenes(ctx).await?;
        let within = within_tolerance(total_ms, target_ms);
        // A reopened Production keeps the Operator's edited Lines as they
        // are; its Scenes follow their new length instead.
        if within || recorded || ctx.production.reopens > 0 || fits_so_far(ctx).await? >= MAX_FITS {
            let tolerance = if within {
                "dalam toleransi"
            } else {
                "di luar toleransi"
            };
            ctx.log(format!(
                "{lines} Line disuarakan · total {} (target {}, {tolerance})",
                clock_time(total_ms),
                clock_time(target_ms)
            ))
            .await?;
            return Ok(StepOutcome::Advance {
                detail: format!("{lines} Line · {}", clock_time(total_ms)),
            });
        }
        fit_story(ctx, total_ms, target_ms).await?;
    }
}

/// Whether `total_ms` is within ±10% of `target_ms`.
fn within_tolerance(total_ms: i64, target_ms: i64) -> bool {
    (total_ms - target_ms).abs() * 10 <= target_ms
}

/// Voices every Line that has no voice yet. Returns how many Lines the
/// Story has.
async fn voice_lines(ctx: &StepContext<'_>) -> Result<usize, StepError> {
    let lines = sqlx::query(
        "SELECT l.id, l.character, l.text, l.voice_asset IS NOT NULL AS voiced \
         FROM lines l JOIN scenes s ON s.id = l.scene_id \
         WHERE s.production_id = $1 ORDER BY s.position, l.position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    let language = ctx.production.niche.settings.language.code();
    let (production, niche) = (ctx.production.id, &ctx.production.niche);
    // A duration fit may bring in a new Character; it needs a voice too.
    cast::cast_new_characters(ctx.studio, production, niche, ctx.production.dry_run).await?;
    let mut conn = ctx.pool().acquire().await?;
    let cast = cast::cast(&mut conn, production, niche).await?;
    drop(conn);
    let mut voiced_count = lines
        .iter()
        .filter(|line| line.try_get::<bool, _>("voiced").unwrap_or(false))
        .count();
    for (number, line) in (1..).zip(&lines) {
        if line.try_get::<bool, _>("voiced")? {
            continue;
        }
        let id: i64 = line.try_get("id")?;
        let speaker: Option<String> = line.try_get("character")?;
        let voice = cast::voice_for(&cast, speaker.as_deref()).ok_or_else(|| {
            crate::Error::Internal(format!("no voice for the speaker {speaker:?}"))
        })?;
        // No voice: the default provider's default voice.
        let voice = match voice.as_str() {
            "" => VoiceId::elevenlabs(""),
            id => VoiceId::parse(id).ok_or_else(|| {
                crate::Error::Internal(format!("unknown voice {id:?} for the speaker {speaker:?}"))
            })?,
        };
        let Some(key_provider) = voice.provider().key_provider() else {
            // A Recorded Line gets its voice at the Recording Gate.
            return Err(ProviderError::fatal(format!(
                "Line {number} direkam dengan suara Operator, tapi belum punya take"
            ))
            .into());
        };
        let request = SpeechRequest {
            text: line.try_get("text")?,
            voice: voice.name().to_owned(),
            language: language.to_owned(),
        };
        let paid = ctx.paid(key_provider).await?;
        let speech = paid
            .speech_for(voice.provider())
            .unwrap_or(&paid.speech)
            .clone();
        let billed = speech.speak(&request).await?;
        drop(paid);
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
        voiced_count += 1;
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
        show_progress(
            ctx,
            &mut tx,
            &format!("Line {voiced_count} dari {}", lines.len()),
        )
        .await?;
        tx.commit().await?;
    }
    Ok(lines.len())
}

/// Shows `detail` on the running step, e.g. `Line 3 dari 14`.
async fn show_progress(
    ctx: &StepContext<'_>,
    tx: &mut PgConnection,
    detail: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE production_steps SET detail = $3 WHERE production_id = $1 AND step = $2")
        .bind(ctx.production.id.get())
        .bind(ctx.step.slug())
        .bind(detail)
        .execute(tx)
        .await?;
    Ok(())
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
    tx: &mut PgConnection,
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

async fn fits_so_far(ctx: &StepContext<'_>) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar("SELECT fits FROM stories WHERE production_id = $1")
        .bind(ctx.production.id.get())
        .fetch_one(ctx.pool())
        .await
}

/// A saved Scene and its Lines, with their ids.
struct SavedScene {
    id: i64,
    beat: Option<String>,
    title: String,
    visual_description: String,
    lines: Vec<SavedLine>,
}

struct SavedLine {
    id: i64,
    character: Option<String>,
    text: String,
    delivery: Option<String>,
    voice_asset: Option<String>,
}

async fn saved_story(ctx: &StepContext<'_>) -> Result<Vec<SavedScene>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT s.id AS scene_id, s.beat, s.title, s.visual_description, l.id AS line_id, \
         l.character, l.text, l.delivery, l.voice_asset FROM scenes s LEFT JOIN lines l ON l.scene_id = s.id \
         WHERE s.production_id = $1 ORDER BY s.position, l.position",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    let mut scenes: Vec<SavedScene> = Vec::new();
    for row in &rows {
        let scene_id: i64 = row.try_get("scene_id")?;
        if scenes.last().is_none_or(|scene| scene.id != scene_id) {
            scenes.push(SavedScene {
                id: scene_id,
                beat: row.try_get("beat")?,
                title: row.try_get("title")?,
                visual_description: row.try_get("visual_description")?,
                lines: Vec::new(),
            });
        }
        if let Some(line_id) = row.try_get::<Option<i64>, _>("line_id")?
            && let Some(scene) = scenes.last_mut()
        {
            scene.lines.push(SavedLine {
                id: line_id,
                character: row.try_get("character")?,
                text: row.try_get("text")?,
                delivery: row.try_get("delivery")?,
                voice_asset: row.try_get("voice_asset")?,
            });
        }
    }
    Ok(scenes)
}

/// Asks the writer to trim or extend the Story towards the word count that
/// lands on the target at the pace it was voiced, and saves the result:
/// changed Lines lose their voice, unchanged ones keep it. The revision,
/// its cost, and the fit count are recorded in one transaction.
async fn fit_story(ctx: &StepContext<'_>, total_ms: i64, target_ms: i64) -> Result<(), StepError> {
    let saved = saved_story(ctx).await?;
    let (title, mood): (String, String) =
        sqlx::query_as("SELECT title, mood FROM stories WHERE production_id = $1")
            .bind(ctx.production.id.get())
            .fetch_one(ctx.pool())
            .await?;
    let story = StoryDraft {
        title,
        mood,
        scenes: saved
            .iter()
            .map(|scene| SceneDraft {
                // A fit keeps the saved Sound Effects of every Scene it
                // keeps (see `apply`), so they are not sent.
                sound_effects: Vec::new(),
                beat: scene.beat.clone(),
                title: scene.title.clone(),
                visual_description: scene.visual_description.clone(),
                lines: scene
                    .lines
                    .iter()
                    .map(|line| LineDraft {
                        character: line.character.clone(),
                        text: line.text.clone(),
                        delivery: line.delivery.clone(),
                    })
                    .collect(),
            })
            .collect(),
    };
    let words: i64 = saved
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| i64::try_from(line.text.split_whitespace().count()).unwrap_or(0))
        .sum();
    let line_count = saved.iter().map(|scene| scene.lines.len()).sum::<usize>();
    let word_target = (words * target_ms + total_ms / 2) / total_ms.max(1);
    let brief = FitBrief {
        story,
        language: ctx.production.niche.settings.language.code().to_owned(),
        duration_seconds: ctx.production.format.duration_seconds,
        voiced_ms: u32::try_from(total_ms).unwrap_or(u32::MAX),
        word_target: u32::try_from(word_target.max(i64::try_from(line_count).unwrap_or(1)))
            .unwrap_or(u32::MAX),
    };
    let billed = ctx
        .paid(crate::Provider::Anthropic)
        .await?
        .writer
        .fit_story(&brief)
        .await?;
    let revised = &billed.value;
    let empty = revised.scenes.is_empty()
        || revised
            .scenes
            .iter()
            .any(|scene| scene.lines.iter().all(|line| line.text.trim().is_empty()));
    if empty {
        return Err(ProviderError::retryable(
            "the writer returned a fitted Story with an empty Scene",
        )
        .into());
    }

    let mut tx = ctx.begin().await?;
    let mut dropped_voices = Vec::new();
    let changed = apply(ctx, &mut tx, &saved, revised, &mut dropped_voices).await?;
    if !dropped_voices.is_empty() {
        sqlx::query("DELETE FROM production_assets WHERE production_id = $1 AND key = ANY($2)")
            .bind(ctx.production.id.get())
            .bind(&dropped_voices)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE stories SET fits = fits + 1, updated_at = $2 WHERE production_id = $1")
        .bind(ctx.production.id.get())
        .bind(ctx.now())
        .execute(&mut *tx)
        .await?;
    let longer = total_ms > target_ms;
    let note = if longer {
        "Story dipangkas agar pas durasi"
    } else {
        "Story diperpanjang agar pas durasi"
    };
    ctx.charge(&mut tx, Capability::Writing, &billed, note)
        .await?;
    tx.commit().await?;
    for key in &dropped_voices {
        // The record is gone; a file left behind is only wasted disk.
        let _ = tokio::fs::remove_file(ctx.asset_path(key)).await;
    }
    ctx.log(format!(
        "Suara {} dari target {} · {note} ({changed} Line diubah)",
        clock_time(total_ms),
        clock_time(target_ms)
    ))
    .await?;
    Ok(())
}

/// Saves `revised` over `saved`, Scene by Scene and Line by Line in order.
/// Returns how many Lines changed (and so need voicing again); the voice
/// assets of removed Lines are added to `dropped_voices`.
async fn apply(
    ctx: &StepContext<'_>,
    tx: &mut PgConnection,
    saved: &[SavedScene],
    revised: &StoryDraft,
    dropped_voices: &mut Vec<String>,
) -> Result<usize, sqlx::Error> {
    let mut changed = 0;
    for (position, draft) in (0i32..).zip(&revised.scenes) {
        let lines: Vec<&LineDraft> = draft
            .lines
            .iter()
            .filter(|line| !line.text.trim().is_empty())
            .collect();
        let Some(scene) = saved.get(position as usize) else {
            let scene_id: i64 = sqlx::query_scalar(
                "INSERT INTO scenes (production_id, position, beat, title, visual_description) \
                 VALUES ($1, $2, $3, $4, $5) RETURNING id",
            )
            .bind(ctx.production.id.get())
            .bind(position)
            .bind(&draft.beat)
            .bind(&draft.title)
            .bind(&draft.visual_description)
            .fetch_one(&mut *tx)
            .await?;
            for (line_position, line) in (0i32..).zip(&lines) {
                insert_line(tx, scene_id, line_position, line).await?;
                changed += 1;
            }
            crate::sound_effects::insert(tx, scene_id, &draft.sound_effects).await?;
            continue;
        };
        let same_scene = scene.visual_description == draft.visual_description
            && scene.title == draft.title
            && scene.beat == draft.beat;
        if !same_scene {
            sqlx::query(
                "UPDATE scenes SET visual_description = $2, title = $3, beat = $4 WHERE id = $1",
            )
            .bind(scene.id)
            .bind(&draft.visual_description)
            .bind(&draft.title)
            .bind(&draft.beat)
            .execute(&mut *tx)
            .await?;
        }
        for (line_position, line) in (0i32..).zip(&lines) {
            let text = line.text.trim();
            match scene.lines.get(line_position as usize) {
                // An unchanged Line keeps its voice and its delivery note.
                Some(old) if old.text == text && old.character == line.character => {}
                Some(old) => {
                    // The writer's note for the changed Line, else the old one.
                    let delivery = line
                        .delivery
                        .as_deref()
                        .and_then(delivery_note)
                        .or_else(|| old.delivery.clone());
                    sqlx::query(
                        "UPDATE lines SET text = $2, character = $3, delivery = $4, \
                         voice_asset = NULL, duration_ms = NULL, start_ms = NULL, words = NULL \
                         WHERE id = $1",
                    )
                    .bind(old.id)
                    .bind(text)
                    .bind(&line.character)
                    .bind(delivery)
                    .execute(&mut *tx)
                    .await?;
                    changed += 1;
                }
                None => {
                    insert_line(tx, scene.id, line_position, line).await?;
                    changed += 1;
                }
            }
        }
        for old in scene.lines.iter().skip(lines.len()) {
            sqlx::query("DELETE FROM lines WHERE id = $1")
                .bind(old.id)
                .execute(&mut *tx)
                .await?;
            dropped_voices.extend(old.voice_asset.clone());
        }
    }
    for scene in saved.iter().skip(revised.scenes.len()) {
        sqlx::query("DELETE FROM scenes WHERE id = $1")
            .bind(scene.id)
            .execute(&mut *tx)
            .await?;
        dropped_voices.extend(scene.lines.iter().filter_map(|l| l.voice_asset.clone()));
    }
    Ok(changed)
}

async fn insert_line(
    tx: &mut PgConnection,
    scene: i64,
    position: i32,
    line: &LineDraft,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO lines (scene_id, position, character, text, delivery) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(scene)
    .bind(position)
    .bind(&line.character)
    .bind(line.text.trim())
    .bind(line.delivery.as_deref().and_then(delivery_note))
    .execute(tx)
    .await?;
    Ok(())
}
