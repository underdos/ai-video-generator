//! The Quality Check per Scene (US 73–75): Claude vision judges each
//! generated Scene visual against its description and for visible defects.
//! A failing Motion Clip is made again, up to the Niche's limit
//! ([`crate::QualityCheckSettings`]), then Downgraded to an Animated Still;
//! when that Animated Still fails too, the Production pauses for the
//! Operator, even on Autopilot. The Operator uses the still anyway, has it
//! made again, or cancels the Production ([`Studio::decide_quality_check`]).
//!
//! The checks run in the Visuals step (`pipeline::visuals`); this module
//! reports them ([`Studio::quality_check`]) and records the pause.

use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use crate::pipeline::{self, Step};
use crate::storyboard_gate::VisualKind;
use crate::telegram::{NotificationEvent, notify};
use crate::{Error, ProductionId, ProductionStatus, StepState, Studio};

/// Where one Scene's Quality Check stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityStatus {
    /// Not judged yet.
    Waiting,
    /// Its Motion Clip failed and is being made again; `attempt` is the
    /// attempt now, from 2.
    Retrying { attempt: u32 },
    /// The visual passed.
    Passed,
    /// The Motion Clip failed `attempts` times and the Scene became an
    /// Animated Still.
    Downgraded { attempts: u32 },
    /// The Animated Still failed too: the Production waits for the
    /// Operator.
    Failed,
    /// The Operator used the failing Animated Still anyway.
    Accepted,
}

/// One Scene's Quality Check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneQuality {
    pub id: i64,
    /// 1-based, in Story order.
    pub number: u32,
    pub visual_kind: VisualKind,
    pub status: QualityStatus,
    /// Why each failed check failed, oldest first.
    pub reasons: Vec<String>,
    /// The passing verdict's summary.
    pub note: Option<String>,
    /// Asset key of the Scene's still.
    pub still: Option<String>,
}

/// An Animated Still failed its Quality Check; the Production waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityPause {
    /// The Scene's number, from 1.
    pub scene: u32,
    /// Why each of its checks failed, oldest first.
    pub reasons: Vec<String>,
}

/// The Quality Check of a Production's Scenes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityCheckReport {
    /// Motion Clip attempts a Scene gets, from the Niche.
    pub max_attempts: u8,
    pub scenes: Vec<SceneQuality>,
    pub pause: Option<QualityPause>,
}

/// The Operator's answer to a [`QualityPause`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityDecision {
    /// Use the failing Animated Still as it is and go on.
    Accept,
    /// Make the Scene's still again, avoiding what failed, and check it.
    RegenerateStill,
    /// End the Production; what it spent is not refunded.
    Cancel,
}

#[derive(Debug, thiserror::Error)]
pub enum QualityDecisionError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production is not paused by a failed Quality Check")]
    NotPaused,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for QualityDecisionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

fn status_of(code: Option<&str>, attempts: u32, kind: VisualKind) -> Result<QualityStatus, Error> {
    Ok(match code {
        Some("passed") => QualityStatus::Passed,
        Some("downgraded") => QualityStatus::Downgraded { attempts },
        Some("failed") => QualityStatus::Failed,
        Some("accepted") => QualityStatus::Accepted,
        Some(other) => {
            return Err(Error::Internal(format!(
                "unknown Quality Check status {other:?}"
            )));
        }
        None if attempts == 0 => QualityStatus::Waiting,
        // Downgraded; its Animated Still is not judged yet.
        None if kind == VisualKind::AnimatedStill => QualityStatus::Downgraded { attempts },
        None => QualityStatus::Retrying {
            attempt: attempts + 1,
        },
    })
}

/// Pauses `production` at `step` within the caller's transaction: Scene
/// `scene`'s Animated Still failed its Quality Check.
pub(crate) async fn pause(
    tx: &mut PgConnection,
    production: ProductionId,
    step: Step,
    scene: u32,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    pipeline::set_step_state(
        tx,
        production,
        step,
        StepState::Waiting,
        Some("Quality Check gagal"),
        now,
    )
    .await?;
    sqlx::query("UPDATE productions SET status = 'waiting', updated_at = $2 WHERE id = $1")
        .bind(production.get())
        .bind(now)
        .execute(&mut *tx)
        .await?;
    let message = format!(
        "Menunggu keputusan Anda: Animated Still Scene {scene} gagal Quality Check \
         (Autopilot tidak berlaku)"
    );
    pipeline::log_event(tx, production, step, &message, now).await?;
    notify(tx, production, NotificationEvent::QualityPause, now).await?;
    // A Production waiting for the Operator does not hold a place.
    pipeline::admit(tx, now).await
}

impl Studio {
    /// The Quality Check of the Production `id`'s Scenes, once it reached
    /// the Visuals step. `None` before that, and when its Niche has the
    /// check off and no Scene was checked.
    pub async fn quality_check(
        &self,
        id: ProductionId,
    ) -> Result<Option<QualityCheckReport>, Error> {
        let row = sqlx::query(
            "SELECT p.status, p.step, p.visual_source, n.quality_check, n.quality_check_attempts \
             FROM productions p JOIN niches n ON n.id = p.niche_id WHERE p.id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        // A coded Production's Scenes are checked in their own loop
        // ([`Studio::coded_scenes`]).
        if row.try_get::<String, _>("visual_source")? == "coded" {
            return Ok(None);
        }
        let step: String = row.try_get("step")?;
        let step = Step::from_slug(&step)
            .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?;
        let position = |step: Step| Step::ALL.iter().position(|each| *each == step);
        if position(step) < position(Step::Visuals) {
            return Ok(None);
        }
        let status: String = row.try_get("status")?;
        let enabled: bool = row.try_get("quality_check")?;
        let max_attempts = u8::try_from(row.try_get::<i16, _>("quality_check_attempts")?)
            .unwrap_or(crate::DEFAULT_QUALITY_CHECK_ATTEMPTS);

        let rows = sqlx::query(
            "SELECT id, position, visual_kind, quality_status, quality_attempts, quality_reasons, \
             quality_note, still_asset FROM scenes WHERE production_id = $1 ORDER BY position",
        )
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;
        let mut scenes = Vec::with_capacity(rows.len());
        for row in &rows {
            let kind: String = row.try_get("visual_kind")?;
            let kind = VisualKind::from_code(&kind)
                .ok_or_else(|| Error::Internal(format!("unknown visual kind {kind:?}")))?;
            let code: Option<String> = row.try_get("quality_status")?;
            let attempts = u32::try_from(row.try_get::<i32, _>("quality_attempts")?).unwrap_or(0);
            scenes.push(SceneQuality {
                id: row.try_get("id")?,
                number: u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0),
                visual_kind: kind,
                status: status_of(code.as_deref(), attempts, kind)?,
                reasons: row.try_get("quality_reasons")?,
                note: row.try_get("quality_note")?,
                still: row.try_get("still_asset")?,
            });
        }
        let checked = scenes
            .iter()
            .any(|scene| scene.status != QualityStatus::Waiting);
        if !enabled && !checked {
            return Ok(None);
        }
        let pause = (status == ProductionStatus::Waiting.code() && step == Step::Visuals)
            .then(|| {
                scenes
                    .iter()
                    .find(|scene| scene.status == QualityStatus::Failed)
                    .map(|scene| QualityPause {
                        scene: scene.number,
                        reasons: scene.reasons.clone(),
                    })
            })
            .flatten();
        Ok(Some(QualityCheckReport {
            max_attempts,
            scenes,
            pause,
        }))
    }

    /// Answers the failed Quality Check the Production `id` waits at.
    pub async fn decide_quality_check(
        &self,
        id: ProductionId,
        decision: QualityDecision,
    ) -> Result<(), QualityDecisionError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT status, step FROM productions WHERE id = $1 FOR UPDATE")
            .bind(id.get())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(QualityDecisionError::ProductionNotFound)?;
        let status: String = row.try_get("status")?;
        let step: String = row.try_get("step")?;
        if status != ProductionStatus::Waiting.code() || step != Step::Visuals.slug() {
            return Err(QualityDecisionError::NotPaused);
        }
        let failed = sqlx::query(
            "SELECT id, position, quality_reasons FROM scenes \
             WHERE production_id = $1 AND quality_status = 'failed' ORDER BY position LIMIT 1",
        )
        .bind(id.get())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(QualityDecisionError::NotPaused)?;
        let scene: i64 = failed.try_get("id")?;
        let number = failed.try_get::<i32, _>("position")? + 1;
        let reasons: Vec<String> = failed.try_get("quality_reasons")?;

        match decision {
            QualityDecision::Accept | QualityDecision::RegenerateStill => {
                let message = if decision == QualityDecision::Accept {
                    sqlx::query("UPDATE scenes SET quality_status = 'accepted' WHERE id = $1")
                        .bind(scene)
                        .execute(&mut *tx)
                        .await?;
                    format!(
                        "Scene {number} · Animated Still dipakai meski gagal Quality Check \
                         (keputusan Operator)"
                    )
                } else {
                    let avoid = reasons.last().cloned().unwrap_or_default();
                    sqlx::query(
                        "UPDATE scenes SET quality_status = NULL, still_regenerating = true, \
                         still_feedback = $2, still_error = NULL WHERE id = $1",
                    )
                    .bind(scene)
                    .bind(format!("Perbaiki, jangan ada: {avoid}"))
                    .execute(&mut *tx)
                    .await?;
                    format!(
                        "Scene {number} · still dibuat ulang lalu diperiksa lagi (keputusan Operator)"
                    )
                };
                sqlx::query(
                    "UPDATE production_steps SET state = 'pending', detail = NULL, \
                     finished_at = NULL, retries = 0 WHERE production_id = $1 AND step = $2",
                )
                .bind(id.get())
                .bind(Step::Visuals.slug())
                .execute(&mut *tx)
                .await?;
                pipeline::log_event(&mut tx, id, Step::Visuals, &message, now).await?;
                pipeline::queue_production(&mut tx, id, Step::Visuals, now).await?;
            }
            QualityDecision::Cancel => {
                sqlx::query(
                    "UPDATE productions SET status = 'cancelled', updated_at = $2, \
                     finished_at = $2 WHERE id = $1",
                )
                .bind(id.get())
                .bind(now)
                .execute(&mut *tx)
                .await?;
                pipeline::set_step_state(
                    &mut tx,
                    id,
                    Step::Visuals,
                    StepState::Failed,
                    Some("Produksi dibatalkan"),
                    now,
                )
                .await?;
                pipeline::log_event(
                    &mut tx,
                    id,
                    Step::Visuals,
                    "Produksi dibatalkan oleh Operator setelah Quality Check gagal",
                    now,
                )
                .await?;
            }
        }
        tx.commit().await?;
        tracing::info!(production = id.get(), ?decision, "Quality Check decision");
        Ok(())
    }
}
