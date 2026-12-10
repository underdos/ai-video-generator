//! Reopening a finished Production (US 94–97): the Operator changes the
//! Background Music, has one Scene's visual made again with feedback, edits
//! a Line, or picks another Captions style, and the Final Video is
//! assembled again. Every step skips what it has recorded, so only what
//! changed is made and charged; every other Working File is reused.
//!
//! Working Files are kept for the retention after the Final Video is made
//! ([`Studio::with_working_files_retention`]); then
//! [`Studio::delete_expired_working_files`] deletes them, keeping the Final
//! Video and Publish Kit, and the Production can no longer be reopened.

use std::collections::BTreeSet;
use std::time::Duration;

use providers::voices::VoiceProvider;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use crate::coded_revision::{CodedRevisionKind, insert_pending};
use crate::pipeline::{
    self, FINAL_VIDEO, PlannedScene, Step, THUMBNAIL_PREFIX, VOICE_TRACK, still_request,
};
use crate::storyboard_gate::VisualKind;
use crate::{
    CaptionStyle, Cost, Error, Format, LineId, MusicMode, Niche, ProductionId, ProductionStatus,
    SceneId, Studio, generated_music_cost,
};

/// What reopening the Production can change, what each change costs, and
/// how long it can still be reopened.
#[derive(Debug, Clone, PartialEq)]
pub struct ReopenOptions {
    pub production: ProductionId,
    /// The retention passed (or the Working Files are deleted): it can no
    /// longer be reopened.
    pub expired: bool,
    /// Until when the Working Files are kept.
    pub working_files_until: OffsetDateTime,
    /// When they were deleted, once the retention passed.
    pub working_files_deleted_at: Option<OffsetDateTime>,
    pub retention: time::Duration,
    /// How many Working Files the Production has.
    pub working_files: u32,
    pub music: ReopenMusic,
    /// In Story order.
    pub scenes: Vec<ReopenScene>,
    /// In Story order.
    pub lines: Vec<ReopenLine>,
    /// The Captions style in force; `None` when the Niche burns no
    /// Captions in, so there is no style to change.
    pub captions: Option<CaptionStyle>,
}

/// The Background Music, and what new music costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenMusic {
    /// The Story's mood, which new music follows.
    pub mood: String,
    /// The current music (asset key).
    pub file: Option<String>,
    /// Where new music comes from.
    pub source: MusicMode,
    /// What new music costs (nothing from the Niche's library).
    pub cost: Cost,
}

/// A Scene whose visual can be made again.
#[derive(Debug, Clone, PartialEq)]
pub struct ReopenScene {
    pub id: SceneId,
    /// 1-based, in Story order.
    pub number: u32,
    pub title: String,
    pub visual_kind: VisualKind,
    /// Its still (asset key).
    pub still: Option<String>,
    /// How many Motion Clip files it has.
    pub clips: u32,
    /// What its still (and Motion Clip) cost made again.
    pub cost: Cost,
}

/// A Line that can be edited (and voiced again).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenLine {
    pub id: LineId,
    /// The number of its Scene.
    pub scene: u32,
    /// `None` = the Narrator.
    pub character: Option<String>,
    pub text: String,
    /// How long it is voiced.
    pub duration: Duration,
    /// Spoken in the Operator's own voice: a change is recorded again at
    /// the Recording Gate, at no cost.
    pub recorded: bool,
    /// What voicing 1,000 characters of it again costs: its voice
    /// provider's price; nothing for Azure, a Recorded Line, or a Dry Run.
    pub voice_price_per_1000_characters: Cost,
}

impl ReopenLine {
    /// What voicing it again with `text` costs.
    pub fn cost(&self, text: &str) -> Cost {
        voice_cost(self.voice_price_per_1000_characters, text)
    }
}

/// What the Operator changes when reopening a Production.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReopenChanges {
    /// New Background Music for the Story's mood.
    pub music: bool,
    /// Scenes whose visual is made again.
    pub scenes: Vec<SceneChange>,
    /// Lines with new text.
    pub lines: Vec<LineChange>,
    /// Another Captions style.
    pub caption_style: Option<CaptionStyle>,
}

/// Make a Scene's still (and Motion Clip) again, with feedback; for a coded
/// Production, revise the Scene's Coded Scene with an instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneChange {
    pub scene: SceneId,
    /// May be empty. For a coded Production it is the Operator's
    /// instruction to Claude for the Coded Scene ("kamera lebih pelan");
    /// empty writes the Scene again from its Brief.
    pub feedback: String,
}

/// Give a Line new text; it is voiced again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineChange {
    pub line: LineId,
    pub text: String,
}

/// What a reopen with some changes costs and reuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReopenEstimate {
    pub cost: Cost,
    /// Working Files used again as they are, at no cost.
    pub reused: u32,
    /// All the Production's Working Files.
    pub working_files: u32,
}

/// Why a Production could not be reopened.
#[derive(Debug, thiserror::Error)]
pub enum ReopenError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production is not finished")]
    NotDone,
    #[error("the Production's Working Files are gone")]
    Expired,
    #[error("nothing is changed")]
    NothingChanged,
    #[error("that Scene is not in the Production")]
    SceneNotFound,
    #[error("that Line is not in the Production")]
    LineNotFound,
    #[error("a Line cannot be empty")]
    EmptyLine,
    #[error("the Niche burns no Captions in")]
    NoCaptions,
    #[error(
        "a coded Production's Lines cannot change: its Coded Scenes are written for their length"
    )]
    CodedLines,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for ReopenError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// `price` per 1,000 characters of `text`.
fn voice_cost(price: Cost, text: &str) -> Cost {
    let characters = i64::try_from(text.trim().chars().count()).unwrap_or(i64::MAX);
    Cost::from_micros(price.micros().saturating_mul(characters) / 1000)
}

/// A finished Production as a reopen sees it.
struct Finished {
    options: ReopenOptions,
    /// The keys of its Working Files.
    working: BTreeSet<String>,
    /// For each Scene, its planned visual (for the cost of a new one).
    planned: Vec<PlannedScene>,
    /// For each Line (same order as `options.lines`): its voice and its
    /// Scene's mixed audio.
    line_assets: Vec<(LineId, Option<String>, Option<String>)>,
    niche: Niche,
    format: Format,
    dry_run: bool,
    /// A coded Production: a Scene change is a revision of its Coded Scene.
    coded: bool,
}

/// What a set of changes does.
struct Plan {
    cost: Cost,
    /// Working Files made again.
    replaced: BTreeSet<String>,
    /// The first step that runs again.
    from: Step,
    /// For the activity log, e.g. `ulangi visual Scene 2`.
    summary: Vec<String>,
}

impl Studio {
    /// What reopening the Production `id` can change; `None` when it does
    /// not exist or is not finished.
    pub async fn reopen_options(&self, id: ProductionId) -> Result<Option<ReopenOptions>, Error> {
        let mut conn = self.pool.acquire().await?;
        Ok(self
            .finished(&mut conn, id)
            .await?
            .map(|finished| finished.options))
    }

    /// What reopening the Production `id` with `changes` would cost and
    /// reuse.
    pub async fn estimate_reopen(
        &self,
        id: ProductionId,
        changes: &ReopenChanges,
    ) -> Result<ReopenEstimate, ReopenError> {
        let mut conn = self.pool.acquire().await?;
        let finished = self.reopenable(&mut conn, id).await?;
        let plan = self.plan(&finished, changes)?;
        Ok(estimate(&finished, &plan))
    }

    /// Reopens the finished Production `id` with `changes`: it gets in line
    /// at the first step they touch and runs to a new Final Video, making
    /// and charging only what changed. Its gates pass on their own.
    pub async fn reopen_production(
        &self,
        id: ProductionId,
        changes: ReopenChanges,
    ) -> Result<ReopenEstimate, ReopenError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM productions WHERE id = $1 FOR UPDATE")
                .bind(id.get())
                .fetch_optional(&mut *tx)
                .await?;
        if status.is_none() {
            return Err(ReopenError::ProductionNotFound);
        }
        let finished = self.reopenable(&mut tx, id).await?;
        let plan = self.plan(&finished, &changes)?;
        let estimate = estimate(&finished, &plan);

        if changes.music {
            sqlx::query(
                "UPDATE stories SET music_asset = NULL, music_source = NULL \
                 WHERE production_id = $1",
            )
            .bind(id.get())
            .execute(&mut *tx)
            .await?;
        }
        for change in &changes.scenes {
            let feedback = change.feedback.trim();
            if finished.coded {
                // The Visuals step makes the change, renders the Scene's
                // clip again, and leaves the other Scenes' clips alone.
                let kind = if feedback.is_empty() {
                    CodedRevisionKind::Regenerate
                } else {
                    CodedRevisionKind::Revise
                };
                insert_pending(
                    &mut tx,
                    id,
                    change.scene,
                    kind,
                    (!feedback.is_empty()).then_some(feedback),
                    now,
                )
                .await?
                .ok_or(ReopenError::SceneNotFound)?;
                sqlx::query(
                    "UPDATE scenes SET coded_preview_asset = NULL, coded_clip_asset = NULL \
                     WHERE id = $1",
                )
                .bind(change.scene.get())
                .execute(&mut *tx)
                .await?;
                continue;
            }
            sqlx::query(
                "UPDATE scenes SET still_regenerating = true, still_feedback = $2, \
                 still_error = NULL, clip_assets = '{}', quality_status = NULL, \
                 quality_attempts = 0, quality_reasons = '{}', quality_note = NULL \
                 WHERE id = $1",
            )
            .bind(change.scene.get())
            .bind((!feedback.is_empty()).then_some(feedback))
            .execute(&mut *tx)
            .await?;
        }
        for change in &changes.lines {
            sqlx::query(
                "UPDATE lines SET text = $2, voice_asset = NULL, duration_ms = NULL, \
                 start_ms = NULL, words = NULL, timing_estimated = false WHERE id = $1",
            )
            .bind(change.line.get())
            .bind(change.text.trim())
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE scenes SET audio_asset = NULL \
                 WHERE id = (SELECT scene_id FROM lines WHERE id = $1)",
            )
            .bind(change.line.get())
            .execute(&mut *tx)
            .await?;
        }
        if let Some(style) = changes.caption_style {
            sqlx::query("UPDATE productions SET caption_style = $2 WHERE id = $1")
                .bind(id.get())
                .bind(style.slug())
                .execute(&mut *tx)
                .await?;
        }
        // What is made again is no longer recorded, so the steps make it;
        // the files are replaced when the new ones are written.
        let mut dropped: Vec<String> = plan.replaced.iter().cloned().collect();
        dropped.push(FINAL_VIDEO.to_owned());
        sqlx::query("DELETE FROM production_assets WHERE production_id = $1 AND key = ANY($2)")
            .bind(id.get())
            .bind(&dropped)
            .execute(&mut *tx)
            .await?;
        if !changes.scenes.is_empty() {
            // Thumbnails are taken from the stills again.
            sqlx::query(
                "DELETE FROM production_assets WHERE production_id = $1 AND starts_with(key, $2)",
            )
            .bind(id.get())
            .bind(THUMBNAIL_PREFIX)
            .execute(&mut *tx)
            .await?;
        }
        let again: Vec<&str> = Step::ALL
            .iter()
            .skip_while(|step| **step != plan.from)
            .map(|step| step.slug())
            .collect();
        sqlx::query(
            "UPDATE production_steps SET state = 'pending', detail = NULL, started_at = NULL, \
             finished_at = NULL, retries = 0 WHERE production_id = $1 AND step = ANY($2)",
        )
        .bind(id.get())
        .bind(&again)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE productions SET reopens = reopens + 1, error = NULL WHERE id = $1")
            .bind(id.get())
            .execute(&mut *tx)
            .await?;
        let message = format!(
            "Dibuka ulang oleh Operator: {} · perkiraan {}",
            plan.summary.join(", "),
            estimate.cost
        );
        pipeline::log_event(&mut tx, id, plan.from, &message, now).await?;
        pipeline::queue_production(&mut tx, id, plan.from, now).await?;
        tx.commit().await?;
        tracing::info!(
            production = id.get(),
            from = plan.from.slug(),
            "Production reopened"
        );
        Ok(estimate)
    }

    /// Deletes the Working Files of every finished Production whose
    /// retention has passed, keeping its Final Video and Publish Kit.
    /// Returns those Productions.
    pub async fn delete_expired_working_files(&self) -> Result<Vec<ProductionId>, Error> {
        let now = self.clock.now();
        let made_before = now - self.working_files_retention;
        let due: Vec<i64> = sqlx::query_scalar(
            "SELECT p.id FROM productions p JOIN production_assets a \
             ON a.production_id = p.id AND a.key = $1 \
             WHERE p.status = 'done' AND p.working_files_deleted_at IS NULL \
             AND a.created_at <= $2 ORDER BY p.id",
        )
        .bind(FINAL_VIDEO)
        .bind(made_before)
        .fetch_all(&self.pool)
        .await?;
        let mut deleted = Vec::new();
        for id in due {
            let mut tx = self.pool.begin().await?;
            // Checked again under the row lock: a reopen may have come first.
            let still_due: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM productions p JOIN production_assets a \
                 ON a.production_id = p.id AND a.key = $2 \
                 WHERE p.id = $1 AND p.status = 'done' AND p.working_files_deleted_at IS NULL \
                 AND a.created_at <= $3 FOR UPDATE OF p)",
            )
            .bind(id)
            .bind(FINAL_VIDEO)
            .bind(made_before)
            .fetch_one(&mut *tx)
            .await?;
            if !still_due {
                tx.rollback().await?;
                continue;
            }
            sqlx::query(
                "DELETE FROM production_assets WHERE production_id = $1 AND kind = 'working'",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            let kept: Vec<String> = sqlx::query_scalar(
                "SELECT key FROM production_assets WHERE production_id = $1 AND kind = 'final'",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            sqlx::query("UPDATE productions SET working_files_deleted_at = $2 WHERE id = $1")
                .bind(id)
                .bind(now)
                .execute(&mut *tx)
                .await?;
            let message = format!(
                "Working Files dihapus (retensi {} hari) · Final Video & Publish Kit disimpan",
                self.working_files_retention.whole_days()
            );
            let production = ProductionId::from(id);
            pipeline::log_event(&mut tx, production, Step::PublishKit, &message, now).await?;
            tx.commit().await?;
            match self.assets.remove_all_but(production, kept).await {
                Ok(files) => tracing::info!(production = id, files, "Working Files deleted"),
                // Unrecorded files only waste disk; the next run does not
                // come back for them, so say so.
                Err(error) => {
                    tracing::error!(production = id, %error, "deleting Working Files failed");
                }
            }
            deleted.push(production);
        }
        Ok(deleted)
    }

    /// The finished Production `id`, if it can still be reopened.
    async fn reopenable(
        &self,
        conn: &mut PgConnection,
        id: ProductionId,
    ) -> Result<Finished, ReopenError> {
        let finished = match self.finished(conn, id).await? {
            Some(finished) => finished,
            None if self.production_record(id).await?.is_some() => {
                return Err(ReopenError::NotDone);
            }
            None => return Err(ReopenError::ProductionNotFound),
        };
        if finished.options.expired {
            return Err(ReopenError::Expired);
        }
        Ok(finished)
    }

    /// What `changes` to `finished` make again and cost.
    fn plan(&self, finished: &Finished, changes: &ReopenChanges) -> Result<Plan, ReopenError> {
        let options = &finished.options;
        let mut plan = Plan {
            cost: Cost::ZERO,
            replaced: BTreeSet::new(),
            from: Step::PublishKit,
            summary: Vec::new(),
        };
        if finished.coded && !changes.lines.is_empty() {
            return Err(ReopenError::CodedLines);
        }
        for change in &changes.lines {
            let index = options
                .lines
                .iter()
                .position(|line| line.id == change.line)
                .ok_or(ReopenError::LineNotFound)?;
            if change.text.trim().is_empty() {
                return Err(ReopenError::EmptyLine);
            }
            let line = &options.lines[index];
            let (_, voice, mixed) = &finished.line_assets[index];
            plan.replaced.extend(voice.iter().chain(mixed).cloned());
            plan.replaced.insert(VOICE_TRACK.to_owned());
            if line.recorded {
                // The Operator records it again at the Recording Gate.
                plan.summary
                    .push(format!("rekam ulang Line di Scene {}", line.scene));
                starts_at(&mut plan, Step::Recording);
            } else {
                plan.cost += line.cost(&change.text);
                plan.summary
                    .push(format!("edit Line di Scene {}", line.scene));
                starts_at(&mut plan, Step::Voices);
            }
        }
        for change in &changes.scenes {
            let index = options
                .scenes
                .iter()
                .position(|scene| scene.id == change.scene)
                .ok_or(ReopenError::SceneNotFound)?;
            let scene = &options.scenes[index];
            if finished.coded {
                // Claude's calls on the subscription cost nothing; only
                // this Scene's files are made again.
                plan.replaced.extend([
                    format!("coded/scene-{}.preview.mp4", scene.id.get()),
                    format!("coded/scene-{}.mp4", scene.id.get()),
                ]);
                plan.summary.push(format!("revisi Scene {}", scene.number));
                starts_at(&mut plan, Step::Visuals);
                continue;
            }
            plan.cost += if finished.dry_run {
                Cost::ZERO
            } else {
                self.scene_cost(finished, &finished.planned[index], Some(&change.feedback))
            };
            plan.replaced.extend(scene.still.iter().cloned());
            plan.replaced
                .extend(finished.planned[index].clips.iter().cloned());
            plan.summary
                .push(format!("ulangi visual Scene {}", scene.number));
            starts_at(&mut plan, Step::Storyboard);
        }
        if changes.music {
            plan.cost += options.music.cost;
            plan.replaced.extend(options.music.file.iter().cloned());
            plan.summary.push("ganti Background Music".into());
            starts_at(&mut plan, Step::Music);
        }
        if let Some(style) = changes.caption_style {
            let Some(current) = options.captions else {
                return Err(ReopenError::NoCaptions);
            };
            if style != current {
                plan.summary.push(format!("gaya Captions {}", style.name()));
                starts_at(&mut plan, Step::Assembly);
            }
        }
        if plan.summary.is_empty() {
            return Err(ReopenError::NothingChanged);
        }
        Ok(plan)
    }

    /// What making `scene`'s still (with `feedback`) and Motion Clip again
    /// costs on the real providers.
    fn scene_cost(
        &self,
        finished: &Finished,
        scene: &PlannedScene,
        feedback: Option<&str>,
    ) -> Cost {
        let niche = &finished.niche;
        let request = still_request(
            niche,
            finished.format,
            &scene.visual_description,
            feedback,
            &[],
        );
        let mut cost = self.providers.images.quote(&request);
        if scene.kind == VisualKind::MotionClip
            && let Some(model) = &niche.style.video_model
        {
            let fresh = PlannedScene {
                clips: Vec::new(),
                ..scene.clone()
            };
            cost += pipeline::motion_clip_cost(self.providers.video.as_ref(), model, &fresh);
        }
        cost
    }

    /// The finished Production `id` as a reopen sees it; `None` when it
    /// does not exist or is not finished.
    async fn finished(
        &self,
        conn: &mut PgConnection,
        id: ProductionId,
    ) -> Result<Option<Finished>, Error> {
        let Some(record) = self.production_record(id).await? else {
            return Ok(None);
        };
        if record.status != ProductionStatus::Done {
            return Ok(None);
        }
        let row = sqlx::query(
            "SELECT p.working_files_deleted_at, \
             (SELECT created_at FROM production_assets WHERE production_id = p.id AND key = $2) \
                 AS made_at \
             FROM productions p WHERE p.id = $1",
        )
        .bind(id.get())
        .bind(FINAL_VIDEO)
        .fetch_one(&mut *conn)
        .await?;
        let deleted_at: Option<OffsetDateTime> = row.try_get("working_files_deleted_at")?;
        let made_at: Option<OffsetDateTime> = row.try_get("made_at")?;
        let Some(made_at) = made_at else {
            return Ok(None);
        };
        let until = made_at + self.working_files_retention;
        let working: BTreeSet<String> = sqlx::query_scalar(
            "SELECT key FROM production_assets WHERE production_id = $1 AND kind = 'working'",
        )
        .bind(id.get())
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect();

        let scene_rows = sqlx::query(
            "SELECT id, position, title, visual_kind, duration_ms, visual_description, beat, \
             visual_kind_chosen, still_asset, clip_assets, quality_status, quality_attempts, \
             still_regenerating \
             FROM scenes WHERE production_id = $1 ORDER BY position",
        )
        .bind(id.get())
        .fetch_all(&mut *conn)
        .await?;
        let mut planned = Vec::with_capacity(scene_rows.len());
        let mut titles = Vec::with_capacity(scene_rows.len());
        for row in &scene_rows {
            let kind: String = row.try_get("visual_kind")?;
            let duration_ms: Option<i32> = row.try_get("duration_ms")?;
            planned.push(PlannedScene {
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
            });
            titles.push(row.try_get::<String, _>("title")?);
        }

        let line_rows = sqlx::query(
            "SELECT l.id, s.position, l.character, l.text, l.duration_ms, l.voice_asset, \
             s.audio_asset FROM lines l JOIN scenes s ON s.id = l.scene_id \
             WHERE s.production_id = $1 ORDER BY s.position, l.position",
        )
        .bind(id.get())
        .fetch_all(&mut *conn)
        .await?;
        let voice_providers =
            crate::recording_gate::line_voice_providers(&mut *conn, id, &record.niche).await?;
        let mut lines = Vec::with_capacity(line_rows.len());
        let mut line_assets = Vec::with_capacity(line_rows.len());
        for row in &line_rows {
            let line = LineId::from(row.try_get::<i64, _>("id")?);
            let duration_ms: Option<i32> = row.try_get("duration_ms")?;
            // A new Character with no voice yet gets one from the
            // Narrator's provider.
            let provider = voice_providers
                .get(&line.get())
                .copied()
                .flatten()
                .unwrap_or_else(|| crate::cast::narrator_provider(&record.niche));
            lines.push(ReopenLine {
                id: line,
                scene: u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0),
                character: row.try_get("character")?,
                text: row.try_get("text")?,
                duration: Duration::from_millis(
                    u64::try_from(duration_ms.unwrap_or(0)).unwrap_or(0),
                ),
                recorded: provider == VoiceProvider::Operator,
                voice_price_per_1000_characters: if record.dry_run {
                    Cost::ZERO
                } else {
                    provider.price_per_1000_characters()
                },
            });
            line_assets.push((
                line,
                row.try_get("voice_asset")?,
                row.try_get("audio_asset")?,
            ));
        }

        let (mood, music_file): (String, Option<String>) =
            sqlx::query_as("SELECT mood, music_asset FROM stories WHERE production_id = $1")
                .bind(id.get())
                .fetch_optional(&mut *conn)
                .await?
                .unwrap_or_default();

        let niche = record.niche;
        let dry_run = record.dry_run;
        let music_cost = if dry_run || niche.music.source == MusicMode::Library {
            Cost::ZERO
        } else {
            generated_music_cost(record.format)
        };
        let mut finished = Finished {
            options: ReopenOptions {
                production: id,
                expired: deleted_at.is_some() || self.clock.now() >= until,
                working_files_until: until,
                working_files_deleted_at: deleted_at,
                retention: self.working_files_retention,
                working_files: u32::try_from(working.len()).unwrap_or(u32::MAX),
                music: ReopenMusic {
                    mood,
                    file: music_file,
                    source: niche.music.source,
                    cost: music_cost,
                },
                scenes: Vec::new(),
                lines,
                captions: niche
                    .style
                    .captions
                    .then(|| record.caption_style.unwrap_or(niche.style.caption_style)),
            },
            working,
            planned,
            line_assets,
            dry_run,
            coded: niche.style.visual_source.is_coded(),
            niche,
            format: record.format,
        };
        let scenes = finished
            .planned
            .iter()
            .zip(titles)
            .map(|(scene, title)| ReopenScene {
                id: SceneId::from(scene.id),
                number: scene.number,
                title,
                visual_kind: scene.kind,
                still: scene.still.clone(),
                clips: u32::try_from(scene.clips.len()).unwrap_or(u32::MAX),
                cost: if dry_run || finished.coded {
                    Cost::ZERO
                } else {
                    self.scene_cost(&finished, scene, None)
                },
            })
            .collect();
        finished.options.scenes = scenes;
        Ok(Some(finished))
    }
}

/// Makes `plan` start at `step` if that comes before where it starts.
fn starts_at(plan: &mut Plan, step: Step) {
    let position = |step: Step| Step::ALL.iter().position(|s| *s == step);
    if position(step) < position(plan.from) {
        plan.from = step;
    }
}

/// What `plan` costs and reuses of `finished`'s Working Files.
fn estimate(finished: &Finished, plan: &Plan) -> ReopenEstimate {
    let replaced = plan
        .replaced
        .iter()
        .filter(|key| finished.working.contains(*key))
        .count();
    let working_files = finished.options.working_files;
    ReopenEstimate {
        cost: plan.cost,
        reused: working_files.saturating_sub(u32::try_from(replaced).unwrap_or(u32::MAX)),
        working_files,
    }
}
