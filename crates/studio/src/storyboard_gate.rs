//! The Storyboard Gate (spec #1, US 58, 59, 61, 63, 64): what the Operator
//! reviews (each Scene's still, audio, duration, and visual kind; the voiced
//! total and the estimated cost) and how they answer it (regenerate one
//! Scene's still with feedback, or approve). The Storyboard Gate is
//! answered in the web UI only.

use std::path::PathBuf;
use std::time::Duration;

use ledger::Ledger;
use queue::Queue;
use sqlx::Row;

use crate::pipeline::{self, Gate, Step};
use crate::{Cost, Error, ProductionId, ProductionStatus, Studio, Usd};

/// Identifies a Scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SceneId(i64);

impl SceneId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for SceneId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// How a Scene's visual is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualKind {
    /// Made from the Scene's still with camera motion, at assembly.
    AnimatedStill,
    /// A generated video clip (Slice 4).
    MotionClip,
}

impl VisualKind {
    fn from_code(code: &str) -> Option<Self> {
        match code {
            "animated_still" => Some(VisualKind::AnimatedStill),
            "motion_clip" => Some(VisualKind::MotionClip),
            _ => None,
        }
    }
}

/// A Production's Storyboard, as the Storyboard Gate shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Storyboard {
    pub production: ProductionId,
    /// The Production idea, for the page title.
    pub idea: String,
    /// The Production waits at the Storyboard Gate.
    pub at_gate: bool,
    /// In Story order.
    pub scenes: Vec<StoryboardScene>,
    /// Every voiced Line on one track (asset key), once mixed.
    pub voice_track: Option<String>,
    /// The voiced length of all Scenes together.
    pub voiced: Duration,
    /// What making the Scenes' visuals will cost once approved.
    pub estimated_cost: Cost,
    /// What making one still again costs.
    pub still_price: Cost,
    pub video_budget: Usd,
    /// What the Production has spent so far.
    pub spent: Cost,
}

/// One Scene at the Storyboard Gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryboardScene {
    pub id: SceneId,
    /// 1-based, in Story order.
    pub number: u32,
    pub visual_kind: VisualKind,
    /// The Scene's voiced length.
    pub duration: Duration,
    pub visual_description: String,
    /// Asset key of the still, once made.
    pub still: Option<String>,
    /// Asset key of the Scene's voiced Lines mixed together, once mixed.
    pub audio: Option<String>,
    /// A new still is being made.
    pub regenerating: bool,
    /// The Operator's feedback for the latest regeneration.
    pub feedback: Option<String>,
    /// Why the latest regeneration failed.
    pub regenerate_error: Option<String>,
}

/// Why the Storyboard Gate did not take an answer.
#[derive(Debug, thiserror::Error)]
pub enum StoryboardGateError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production is not waiting at the Storyboard Gate")]
    NotAtGate,
    #[error("the Scene is not part of this Production")]
    SceneNotFound,
    #[error("a still is being made again")]
    Regenerating,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for StoryboardGateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl Studio {
    /// The Storyboard of the Production `id`, if the Production exists.
    pub async fn storyboard(&self, id: ProductionId) -> Result<Option<Storyboard>, Error> {
        let Some(record) = self.production_record(id).await? else {
            return Ok(None);
        };
        let rows = sqlx::query(
            "SELECT id, position, visual_kind, duration_ms, visual_description, still_asset, \
             audio_asset, still_regenerating, still_feedback, still_error \
             FROM scenes WHERE production_id = $1 ORDER BY position",
        )
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;
        let mut scenes = Vec::with_capacity(rows.len());
        for row in &rows {
            let kind: String = row.try_get("visual_kind")?;
            let duration_ms: Option<i32> = row.try_get("duration_ms")?;
            scenes.push(StoryboardScene {
                id: SceneId(row.try_get("id")?),
                number: u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0),
                visual_kind: VisualKind::from_code(&kind)
                    .ok_or_else(|| Error::Internal(format!("unknown visual kind {kind:?}")))?,
                duration: Duration::from_millis(
                    u64::try_from(duration_ms.unwrap_or(0)).unwrap_or(0),
                ),
                visual_description: row.try_get("visual_description")?,
                still: row.try_get("still_asset")?,
                audio: row.try_get("audio_asset")?,
                regenerating: row.try_get("still_regenerating")?,
                feedback: row.try_get("still_feedback")?,
                regenerate_error: row.try_get("still_error")?,
            });
        }
        let voice_track: Option<String> = sqlx::query_scalar(
            "SELECT key FROM production_assets WHERE production_id = $1 AND key = $2",
        )
        .bind(id.get())
        .bind(pipeline::VOICE_TRACK)
        .fetch_optional(&self.pool)
        .await?;
        let providers = if record.dry_run {
            &self.dry_run_providers
        } else {
            &self.providers
        };
        let sample = scenes
            .first()
            .map_or("", |scene| scene.visual_description.as_str());
        let still_price = providers.images.quote(&pipeline::still_request(
            &record.niche,
            record.format,
            sample,
            None,
        ));
        Ok(Some(Storyboard {
            production: id,
            idea: record.idea,
            at_gate: record.status == ProductionStatus::Waiting && record.step == Step::Storyboard,
            voice_track,
            voiced: scenes.iter().map(|scene| scene.duration).sum(),
            estimated_cost: scenes
                .iter()
                .map(|scene| visual_estimate(scene.visual_kind))
                .sum(),
            still_price,
            video_budget: record.video_budget,
            spent: Ledger::new(self.pool.clone())
                .production_total(id.get())
                .await?,
            scenes,
        }))
    }

    /// Makes the still of `scene` again, with the Operator's `feedback`,
    /// while the Production waits at the Storyboard Gate. It runs in the
    /// background; the Scene shows as regenerating until the new still
    /// replaces the old one.
    pub async fn regenerate_still(
        &self,
        production: ProductionId,
        scene: SceneId,
        feedback: Option<String>,
    ) -> Result<(), StoryboardGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let dry_run = self.lock_at_gate(&mut tx, production).await?;
        let row = sqlx::query(
            "SELECT position, still_regenerating FROM scenes \
             WHERE id = $1 AND production_id = $2 FOR UPDATE",
        )
        .bind(scene.0)
        .bind(production.get())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(StoryboardGateError::SceneNotFound)?;
        if row.try_get::<bool, _>("still_regenerating")? {
            return Err(StoryboardGateError::Regenerating);
        }
        let number = row.try_get::<i32, _>("position")? + 1;
        let feedback = feedback
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        sqlx::query(
            "UPDATE scenes SET still_regenerating = true, still_feedback = $2, \
             still_error = NULL WHERE id = $1",
        )
        .bind(scene.0)
        .bind(&feedback)
        .execute(&mut *tx)
        .await?;
        Queue::enqueue(
            &mut tx,
            &pipeline::regenerate_still_job(production, scene.0, dry_run, now),
        )
        .await?;
        let message = match &feedback {
            Some(_) => format!("Scene {number} · still diulang dengan arahan"),
            None => format!("Scene {number} · still diulang"),
        };
        pipeline::log_event(&mut tx, production, Step::Storyboard, &message, now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Approves the Storyboard: visual production starts.
    pub async fn approve_storyboard(
        &self,
        production: ProductionId,
    ) -> Result<(), StoryboardGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        self.lock_at_gate(&mut tx, production).await?;
        let regenerating: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM scenes WHERE production_id = $1 AND still_regenerating)",
        )
        .bind(production.get())
        .fetch_one(&mut *tx)
        .await?;
        if regenerating {
            return Err(StoryboardGateError::Regenerating);
        }
        pipeline::pass_gate(
            &mut tx,
            production,
            Gate::Storyboard,
            "Storyboard disetujui",
            now,
        )
        .await?;
        tx.commit().await?;
        tracing::info!(production = production.get(), "Storyboard approved");
        Ok(())
    }

    /// Locks the row of `production` in `tx`, if it waits at the
    /// Storyboard Gate.
    async fn lock_at_gate(
        &self,
        tx: &mut sqlx::PgConnection,
        production: ProductionId,
    ) -> Result<bool, StoryboardGateError> {
        let row =
            sqlx::query("SELECT status, step, dry_run FROM productions WHERE id = $1 FOR UPDATE")
                .bind(production.get())
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(StoryboardGateError::ProductionNotFound)?;
        let status: String = row.try_get("status")?;
        let step: String = row.try_get("step")?;
        if status != ProductionStatus::Waiting.code() || step != Step::Storyboard.slug() {
            return Err(StoryboardGateError::NotAtGate);
        }
        Ok(row.try_get("dry_run")?)
    }

    /// The file of the asset `key` of the Production `id`, if the
    /// Production recorded one under that key.
    pub async fn production_asset(
        &self,
        id: ProductionId,
        key: &str,
    ) -> Result<Option<PathBuf>, Error> {
        let recorded: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM production_assets WHERE production_id = $1 AND key = $2)",
        )
        .bind(id.get())
        .bind(key)
        .fetch_one(&self.pool)
        .await?;
        Ok(recorded.then(|| self.assets.path(id, key)))
    }
}

/// What making one Scene's visual costs. An Animated Still is made from
/// the still by the Compositor, for nothing; Motion Clips are priced by the
/// Video Budget estimate (Slice 4).
fn visual_estimate(kind: VisualKind) -> Cost {
    match kind {
        VisualKind::AnimatedStill | VisualKind::MotionClip => Cost::ZERO,
    }
}
