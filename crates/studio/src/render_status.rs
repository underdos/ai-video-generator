//! What a coded Production's Render step shows the Operator (spec #75,
//! ticket #82): the resolution it chose and why, the render ratio, and per
//! Scene its progress. The stored parts are on the Production and its
//! Scenes; the frame being rendered and a render waiting for the one render
//! slot are live, in memory only (a restart of the app loses them, and the
//! step starts again anyway).

use std::collections::HashMap;
use std::sync::Mutex;

use sqlx::Row;

use crate::{Error, ProductionId, Studio};

/// The live part of one Production's Render step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Live {
    scene: u32,
    frame: u32,
    frames: u32,
    waiting: bool,
}

/// The live part of every Production's Render step.
#[derive(Debug, Default)]
pub(crate) struct RenderLive(Mutex<HashMap<i64, Live>>);

impl RenderLive {
    fn set(&self, production: ProductionId, live: Live) {
        self.0
            .lock()
            .expect("the live map is never poisoned")
            .insert(production.get(), live);
    }

    fn get(&self, production: ProductionId) -> Option<Live> {
        self.0
            .lock()
            .expect("the live map is never poisoned")
            .get(&production.get())
            .copied()
    }

    /// Scene `scene` is about to render.
    pub(crate) fn start(&self, production: ProductionId, scene: u32) {
        self.set(
            production,
            Live {
                scene,
                frame: 0,
                frames: 0,
                waiting: false,
            },
        );
    }

    /// A render event of Scene `scene`.
    pub(crate) fn event(&self, production: ProductionId, scene: u32, event: renderer::RenderEvent) {
        let live = match event {
            renderer::RenderEvent::Waiting => Live {
                scene,
                frame: 0,
                frames: 0,
                waiting: true,
            },
            renderer::RenderEvent::Started { frames } => Live {
                scene,
                frame: 0,
                frames,
                waiting: false,
            },
            renderer::RenderEvent::Frame { done, frames } => Live {
                scene,
                frame: done,
                frames,
                waiting: false,
            },
        };
        self.set(production, live);
    }

    /// The Production's Render step is over.
    pub(crate) fn finish(&self, production: ProductionId) {
        self.0
            .lock()
            .expect("the live map is never poisoned")
            .remove(&production.get());
    }
}

/// How one Scene's render stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RenderSceneState {
    /// Not rendered yet (and, in a queue of renders, not started).
    Queued,
    /// Rendering now: `frame` of `frames` frames are done. Both are 0 while
    /// the browser starts.
    Rendering { frame: u32, frames: u32 },
    /// Rendered; its render time over its duration.
    Done { ratio: f64 },
    /// A flagged Title Card (Downgraded or chosen).
    TitleCard,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderSceneStatus {
    pub number: u32,
    pub state: RenderSceneState,
}

/// A coded Production's Render step.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderStatus {
    /// Px on the short side the Production renders at, once the Render step
    /// has chosen it.
    pub short_side: Option<u32>,
    /// Width and height that resolution gives.
    pub size: Option<(u32, u32)>,
    /// The ratio (render time / duration, over the Scenes rendered so far)
    /// this Production has measured.
    pub ratio: Option<f64>,
    /// The last coded Production's ratio the resolution was chosen from.
    pub previous_ratio: Option<f64>,
    /// A render of this Production waits for the one render slot.
    pub waiting: bool,
    /// About how long the Scenes still to render will take: their
    /// duration times the ratio (this Production's, else the previous one).
    pub estimate: Option<std::time::Duration>,
    pub scenes: Vec<RenderSceneStatus>,
}

impl Studio {
    /// The Render step of the coded Production `id`; `None` for a
    /// Production that does not exist or makes generated visuals.
    pub async fn render_status(&self, id: ProductionId) -> Result<Option<RenderStatus>, Error> {
        let Some(production) = sqlx::query(
            "SELECT visual_source, aspect_ratio, render_ratio, render_short_side, \
             render_basis_ratio FROM productions WHERE id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let source: String = production.try_get("visual_source")?;
        if crate::VisualSource::from_slug(&source).is_none_or(|source| !source.is_coded()) {
            return Ok(None);
        }
        let aspect: String = production.try_get("aspect_ratio")?;
        let short_side = production
            .try_get::<Option<i32>, _>("render_short_side")?
            .and_then(|side| u32::try_from(side).ok());
        let size = short_side.and_then(|side| {
            aspect
                .parse::<crate::AspectRatio>()
                .ok()
                .map(|aspect| aspect.frame_size_at(side))
        });
        let rows = sqlx::query(
            "SELECT position, duration_ms, title_card, coded_clip_asset IS NOT NULL AS rendered, \
             render_ratio FROM scenes WHERE production_id = $1 ORDER BY position",
        )
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;
        let live = self.render_live.get(id);
        let mut scenes = Vec::with_capacity(rows.len());
        let mut remaining = 0.0_f64;
        for row in &rows {
            let number = u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0);
            let ratio: Option<f64> = row.try_get("render_ratio")?;
            let title_card: bool = row.try_get("title_card")?;
            let rendered: bool = row.try_get("rendered")?;
            let live = live.filter(|live| live.scene == number && !live.waiting);
            let state = match (rendered, title_card, live) {
                (true, true, _) => RenderSceneState::TitleCard,
                (true, false, _) => RenderSceneState::Done {
                    ratio: ratio.unwrap_or_default(),
                },
                (false, _, Some(live)) => RenderSceneState::Rendering {
                    frame: live.frame,
                    frames: live.frames,
                },
                (false, true, None) => RenderSceneState::TitleCard,
                (false, false, None) => RenderSceneState::Queued,
            };
            let seconds =
                f64::from(row.try_get::<Option<i32>, _>("duration_ms")?.unwrap_or(0)) / 1000.0;
            remaining += match state {
                RenderSceneState::Done { .. } | RenderSceneState::TitleCard => 0.0,
                RenderSceneState::Rendering { frame, frames } if frames > 0 => {
                    seconds * (1.0 - f64::from(frame) / f64::from(frames))
                }
                _ => seconds,
            };
            scenes.push(RenderSceneStatus { number, state });
        }
        let ratio: Option<f64> = production.try_get("render_ratio")?;
        let previous_ratio: Option<f64> = production.try_get("render_basis_ratio")?;
        let estimate = ratio
            .or(previous_ratio)
            .filter(|_| remaining > 0.0)
            .map(|ratio| std::time::Duration::from_secs_f64(remaining * ratio));
        Ok(Some(RenderStatus {
            short_side,
            size,
            ratio,
            previous_ratio,
            waiting: live.is_some_and(|live| live.waiting),
            estimate,
            scenes,
        }))
    }
}
