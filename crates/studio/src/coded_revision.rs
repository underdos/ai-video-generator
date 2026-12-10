//! The Operator's changes to one Coded Scene (spec #75, ticket #87, US
//! 31-34, 47): at the Coded Scenes gate, or when reopening a finished
//! Production, the Operator revises a Scene with an instruction, has it
//! written again from its Brief, or makes it a Title Card, without touching
//! the other Scenes.
//!
//! A change is a row in `coded_scene_revisions`; while it has no outcome it
//! is pending and a job (`visuals.revise_scene`) makes it, so the gate keeps
//! waiting. The Scene then goes through lint and the Quality Check again
//! (`pipeline::coded_scene::apply_revision`); the Operator's Claude calls
//! are counted on the Scene but not against the Production's Scenes x 6
//! limit. The rows are the Scene's revision history.

use sqlx::Row;
use time::OffsetDateTime;

use crate::pipeline::{self, Step};
use crate::storyboard_gate::SceneId;
use crate::{Error, ProductionId, ProductionStatus, Studio};
use queue::Queue;

/// What the Operator asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodedRevisionKind {
    /// Claude changes the Scene's code as the instruction says.
    Revise,
    /// Claude writes the Scene again from its Brief.
    Regenerate,
    /// The Scene becomes a Title Card of its Brief's words.
    TitleCard,
}

impl CodedRevisionKind {
    pub(crate) fn slug(self) -> &'static str {
        match self {
            CodedRevisionKind::Revise => "revise",
            CodedRevisionKind::Regenerate => "regenerate",
            CodedRevisionKind::TitleCard => "title_card",
        }
    }

    pub(crate) fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "revise" => Some(CodedRevisionKind::Revise),
            "regenerate" => Some(CodedRevisionKind::Regenerate),
            "title_card" => Some(CodedRevisionKind::TitleCard),
            _ => None,
        }
    }

    /// For the activity log and the history, e.g. `revisi`.
    pub fn label(self) -> &'static str {
        match self {
            CodedRevisionKind::Revise => "revisi",
            CodedRevisionKind::Regenerate => "tulis ulang",
            CodedRevisionKind::TitleCard => "Title Card",
        }
    }
}

/// How a change ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodedRevisionOutcome {
    /// The Scene passed the checks again.
    Ready,
    /// The Scene became a (flagged) Title Card.
    TitleCard,
    /// The change could not be made; the Scene is as it was.
    Failed,
}

impl CodedRevisionOutcome {
    pub(crate) fn slug(self) -> &'static str {
        match self {
            CodedRevisionOutcome::Ready => "ready",
            CodedRevisionOutcome::TitleCard => "title_card",
            CodedRevisionOutcome::Failed => "failed",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "ready" => Some(CodedRevisionOutcome::Ready),
            "title_card" => Some(CodedRevisionOutcome::TitleCard),
            "failed" => Some(CodedRevisionOutcome::Failed),
            _ => None,
        }
    }
}

/// One entry of a Scene's revision history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodedRevision {
    pub kind: CodedRevisionKind,
    /// The Operator's instruction of a revision.
    pub instruction: Option<String>,
    /// `None` while the change is still being made.
    pub outcome: Option<CodedRevisionOutcome>,
    /// The Quality Check's verdict, or why the change failed.
    pub verdict: Option<String>,
    /// The Claude calls the change took.
    pub calls: u32,
    /// When it was finished (asked, while pending).
    pub at: OffsetDateTime,
}

/// Why a change to a Coded Scene was not taken.
#[derive(Debug, thiserror::Error)]
pub enum CodedSceneChangeError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production is not waiting at the Coded Scenes Gate")]
    NotAtGate,
    #[error("that Scene is not in the Production, or has no Coded Scene yet")]
    SceneNotFound,
    #[error("a Scene of the Production is being revised")]
    Revising,
    #[error("a revision needs an instruction")]
    EmptyInstruction,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for CodedSceneChangeError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl Studio {
    /// Asks Claude to change the Coded Scene as `instruction` says (for
    /// example "kamera lebih pelan"). The Scene is checked again before it
    /// is shown; the Production keeps waiting at the gate meanwhile.
    pub async fn revise_coded_scene(
        &self,
        production: ProductionId,
        scene: SceneId,
        instruction: &str,
    ) -> Result<(), CodedSceneChangeError> {
        let instruction = instruction.trim();
        if instruction.is_empty() {
            return Err(CodedSceneChangeError::EmptyInstruction);
        }
        self.change_coded_scene(
            production,
            scene,
            CodedRevisionKind::Revise,
            Some(instruction),
        )
        .await
    }

    /// Asks Claude to write the Coded Scene again from its Brief.
    pub async fn regenerate_coded_scene(
        &self,
        production: ProductionId,
        scene: SceneId,
    ) -> Result<(), CodedSceneChangeError> {
        self.change_coded_scene(production, scene, CodedRevisionKind::Regenerate, None)
            .await
    }

    /// Makes the Coded Scene a Title Card of its Brief's words.
    pub async fn make_coded_title_card(
        &self,
        production: ProductionId,
        scene: SceneId,
    ) -> Result<(), CodedSceneChangeError> {
        self.change_coded_scene(production, scene, CodedRevisionKind::TitleCard, None)
            .await
    }

    async fn change_coded_scene(
        &self,
        production: ProductionId,
        scene: SceneId,
        kind: CodedRevisionKind,
        instruction: Option<&str>,
    ) -> Result<(), CodedSceneChangeError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT status, step, visual_source, dry_run, \
             budget_pause_estimate_micros IS NOT NULL AS budget_paused \
             FROM productions WHERE id = $1 FOR UPDATE",
        )
        .bind(production.get())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CodedSceneChangeError::ProductionNotFound)?;
        let status: String = row.try_get("status")?;
        let step: String = row.try_get("step")?;
        let source: String = row.try_get("visual_source")?;
        let budget_paused: bool = row.try_get("budget_paused")?;
        if status != ProductionStatus::Waiting.code()
            || step != Step::Visuals.slug()
            || source != "coded"
            || budget_paused
        {
            return Err(CodedSceneChangeError::NotAtGate);
        }
        let dry_run: bool = row.try_get("dry_run")?;
        let revising: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM coded_scene_revisions r \
             JOIN scenes s ON s.id = r.scene_id \
             WHERE s.production_id = $1 AND r.outcome IS NULL)",
        )
        .bind(production.get())
        .fetch_one(&mut *tx)
        .await?;
        if revising {
            return Err(CodedSceneChangeError::Revising);
        }
        let number = insert_pending(&mut tx, production, scene, kind, instruction, now)
            .await?
            .ok_or(CodedSceneChangeError::SceneNotFound)?;
        Queue::enqueue(
            &mut tx,
            &pipeline::revise_scene_job(production, scene.get(), dry_run, now),
        )
        .await?;
        let message = match instruction {
            Some(instruction) => format!("Scene {number} · revisi diminta: {instruction}"),
            None => format!("Scene {number} · {} diminta", kind.label()),
        };
        pipeline::log_event(&mut tx, production, Step::Visuals, &message, now).await?;
        tx.commit().await?;
        tracing::info!(
            production = production.get(),
            scene = scene.get(),
            kind = kind.slug(),
            "Coded Scene change asked"
        );
        Ok(())
    }

    /// The history of each Scene of `production` (by Scene id), oldest
    /// first.
    pub(crate) async fn coded_revisions(
        &self,
        production: ProductionId,
    ) -> Result<Vec<(i64, CodedRevision)>, Error> {
        let rows = sqlx::query(
            "SELECT r.scene_id, r.kind, r.instruction, r.outcome, r.verdict, r.calls, \
             r.created_at, r.finished_at FROM coded_scene_revisions r \
             JOIN scenes s ON s.id = r.scene_id WHERE s.production_id = $1 ORDER BY r.id",
        )
        .bind(production.get())
        .fetch_all(&self.pool)
        .await?;
        let mut revisions = Vec::with_capacity(rows.len());
        for row in &rows {
            let kind: String = row.try_get("kind")?;
            let Some(kind) = CodedRevisionKind::from_slug(&kind) else {
                continue;
            };
            let outcome: Option<String> = row.try_get("outcome")?;
            let created: OffsetDateTime = row.try_get("created_at")?;
            let finished: Option<OffsetDateTime> = row.try_get("finished_at")?;
            revisions.push((
                row.try_get("scene_id")?,
                CodedRevision {
                    kind,
                    instruction: row.try_get("instruction")?,
                    outcome: outcome.as_deref().and_then(CodedRevisionOutcome::from_slug),
                    verdict: row.try_get("verdict")?,
                    calls: u32::try_from(row.try_get::<i32, _>("calls")?).unwrap_or(0),
                    at: finished.unwrap_or(created),
                },
            ));
        }
        Ok(revisions)
    }
}

/// Adds a pending change to `scene` of `production`; returns the Scene's
/// number, or `None` when it is not a Scene of the Production with a Coded
/// Scene. `calls` holds the Scene's manual calls so far, until the change
/// is finished.
pub(crate) async fn insert_pending(
    tx: &mut sqlx::PgConnection,
    production: ProductionId,
    scene: SceneId,
    kind: CodedRevisionKind,
    instruction: Option<&str>,
    now: OffsetDateTime,
) -> Result<Option<u32>, sqlx::Error> {
    let found: Option<(i32, i32)> = sqlx::query_as(
        "SELECT position, coded_manual_calls FROM scenes \
         WHERE id = $1 AND production_id = $2 AND coded_asset IS NOT NULL",
    )
    .bind(scene.get())
    .bind(production.get())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((position, manual_calls)) = found else {
        return Ok(None);
    };
    sqlx::query(
        "INSERT INTO coded_scene_revisions (scene_id, kind, instruction, calls, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(scene.get())
    .bind(kind.slug())
    .bind(instruction)
    .bind(manual_calls)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(Some(u32::try_from(position + 1).unwrap_or(0)))
}
