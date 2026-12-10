//! Where each Coded Scene of a Production stands (spec #75, US 26): being
//! written, checked or fixed, ready, or Downgraded to a flagged Title Card.
//!
//! The Visuals step (`pipeline::coded`) moves a Scene through these states;
//! this module reports them ([`Studio::coded_scenes`]).

use sqlx::Row;

use crate::{Error, ProductionId, SceneId, Studio};

/// Where one Coded Scene stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodedSceneState {
    /// Not reached yet: Scenes are made one at a time, in order.
    Waiting,
    /// Claude is writing its code.
    Writing,
    /// It is being linted, sampled and judged by the Quality Check.
    Checking,
    /// Claude is fixing it after a failed check.
    Fixing,
    /// It passed.
    Ready,
    /// It failed its checks after two fixes and became a Title Card.
    TitleCard,
}

impl CodedSceneState {
    pub(crate) fn slug(self) -> Option<&'static str> {
        match self {
            CodedSceneState::Waiting => None,
            CodedSceneState::Writing => Some("writing"),
            CodedSceneState::Checking => Some("checking"),
            CodedSceneState::Fixing => Some("fixing"),
            CodedSceneState::Ready => Some("ready"),
            CodedSceneState::TitleCard => Some("title_card"),
        }
    }

    pub(crate) fn from_slug(slug: Option<&str>) -> Self {
        match slug {
            Some("writing") => CodedSceneState::Writing,
            Some("checking") => CodedSceneState::Checking,
            Some("fixing") => CodedSceneState::Fixing,
            Some("ready") => CodedSceneState::Ready,
            Some("title_card") => CodedSceneState::TitleCard,
            _ => CodedSceneState::Waiting,
        }
    }
}

/// One Coded Scene's progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodedSceneReport {
    pub scene: SceneId,
    /// 1-based, in Story order.
    pub number: u32,
    /// The Scene's title in the Story.
    pub title: String,
    pub state: CodedSceneState,
    /// How many times Claude fixed it after a failed check (at most 2).
    pub fixes: u32,
    /// The Claude calls it took so far: writing, Quality Checks and fixes,
    /// and the Operator's revisions.
    pub calls: u32,
    /// Of those, the Operator's (not counted against the Production's
    /// limit).
    pub revision_calls: u32,
    /// Why each failed check failed, oldest first.
    pub reasons: Vec<String>,
    /// Why it became a Title Card.
    pub note: Option<String>,
}

impl Studio {
    /// The state of each Coded Scene of Production `id`, in Story order.
    /// Empty for a Production that is not coded, or whose Visuals step has
    /// not started.
    pub async fn coded_scenes(&self, id: ProductionId) -> Result<Vec<CodedSceneReport>, Error> {
        let rows = sqlx::query(
            "SELECT s.id, s.position, s.title, s.coded_state, s.coded_fixes, s.coded_calls, \
             s.coded_reasons, s.coded_note, s.coded_manual_calls \
             FROM scenes s JOIN productions p ON p.id = s.production_id \
             WHERE s.production_id = $1 AND p.visual_source = 'coded' ORDER BY s.position",
        )
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;
        let mut scenes = Vec::with_capacity(rows.len());
        for row in &rows {
            let state: Option<String> = row.try_get("coded_state")?;
            scenes.push(CodedSceneReport {
                scene: SceneId::from(row.try_get::<i64, _>("id")?),
                number: u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0),
                title: row.try_get("title")?,
                state: CodedSceneState::from_slug(state.as_deref()),
                fixes: u32::try_from(row.try_get::<i32, _>("coded_fixes")?).unwrap_or(0),
                calls: u32::try_from(
                    row.try_get::<i32, _>("coded_calls")?
                        + row.try_get::<i32, _>("coded_manual_calls")?,
                )
                .unwrap_or(0),
                revision_calls: u32::try_from(row.try_get::<i32, _>("coded_manual_calls")?)
                    .unwrap_or(0),
                reasons: row.try_get("coded_reasons")?,
                note: row.try_get("coded_note")?,
            });
        }
        if scenes
            .iter()
            .all(|scene| scene.state == CodedSceneState::Waiting)
        {
            scenes.clear();
        }
        Ok(scenes)
    }
}
