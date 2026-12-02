//! The Idea Gate (US 23–27, 37–40): a Production started from research
//! waits here with the Ideas its research run proposed, each with Trend
//! Evidence and three scores. The Operator picks one (optionally reworded),
//! rejects them all and asks for another run with guidance, or rejects them
//! all and ends the Production.

use providers::research::{Evidence, SignalKind, TrendSourceKind};
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use crate::pipeline::{self, Gate, Step};
use crate::{Error, ProductionId, ProductionStatus, StepState, Studio};

/// Identifies a researched Idea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IdeaId(i64);

impl IdeaId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for IdeaId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// Where the Idea Gate of a Production stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdeaGateState {
    /// A research run is under way (or waiting to retry).
    Researching,
    /// The Ideas wait for the Operator.
    Waiting,
    /// The Operator chose an Idea; the Production moved on.
    Chosen,
    /// The Operator rejected every Idea and ended the Production.
    Rejected,
    /// Research failed, and with it the Production.
    Failed,
}

/// One stage of a research run, as the progress screen lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchStageKind {
    /// A trend source gathering signals.
    Source(TrendSourceKind),
    /// The writer scoring trend, Niche fit, and Novelty.
    Scoring,
    /// Keeping the best Ideas with their Trend Evidence.
    Composing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageState {
    Pending,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchStage {
    pub kind: ResearchStageKind,
    pub state: StageState,
    /// What the stage looked at or made: pages or videos read (a source),
    /// past videos compared (scoring), Ideas kept (composing).
    pub count: Option<u32>,
    /// Why a source gave nothing.
    pub error: Option<String>,
}

/// A researched Idea at the gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchedIdea {
    pub id: IdeaId,
    pub title: String,
    pub angle: String,
    /// Where it trends, e.g. `Trending · TikTok & YouTube`.
    pub source_label: String,
    pub trend: u8,
    pub niche_fit: u8,
    pub novelty: u8,
    /// The mean of the three scores; Ideas are listed highest first.
    pub score: u8,
    pub evidence: Vec<Evidence>,
    /// Why it trends.
    pub reasoning: String,
    /// The Operator reworded it.
    pub edited: bool,
    /// The Production's Idea.
    pub chosen: bool,
}

/// The Idea Gate of a Production.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdeaGate {
    pub production: ProductionId,
    pub niche_name: String,
    pub dry_run: bool,
    pub state: IdeaGateState,
    /// The research run shown, numbered from 1.
    pub round: u32,
    /// The Operator's guidance for this run.
    pub guidance: Option<String>,
    pub stages: Vec<ResearchStage>,
    /// The run's Ideas, highest score first; empty until it finishes.
    pub ideas: Vec<ResearchedIdea>,
    /// Ideas the run dropped below the Novelty threshold.
    pub discarded: u32,
    pub novelty_threshold: u8,
    pub started_at: OffsetDateTime,
    /// When the run finished.
    pub researched_at: Option<OffsetDateTime>,
    /// Why research failed.
    pub error: Option<String>,
}

/// The Operator's wording of an Idea.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdeaEdit {
    pub title: String,
    pub angle: String,
}

#[derive(Debug, thiserror::Error)]
pub enum IdeaGateError {
    #[error("the Production does not exist")]
    NotFound,
    /// The Production is not waiting at the Idea Gate (researching, already
    /// answered, ended, or its Idea was the Operator's own).
    #[error("the Production is not waiting at the Idea Gate")]
    NotWaiting,
    /// No such Idea among the ones the gate offers now.
    #[error("the Idea is not offered at the Idea Gate")]
    IdeaNotFound,
    #[error("an Idea needs a title")]
    TitleMissing,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for IdeaGateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl Studio {
    /// The Idea Gate of the Production `id`: its research progress and the
    /// Ideas it offers. `None` when the Production does not exist or its
    /// Idea was the Operator's own.
    pub async fn idea_gate(&self, id: ProductionId) -> Result<Option<IdeaGate>, Error> {
        let Some(production) = sqlx::query(
            "SELECT p.status, p.step, p.dry_run, p.idea_id, p.error, n.name AS niche_name, \
             n.novelty_threshold FROM productions p JOIN niches n ON n.id = p.niche_id \
             WHERE p.id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let Some(run) = sqlx::query(
            "SELECT round, guidance, stage, past_videos, discarded, started_at, finished_at \
             FROM idea_research WHERE production_id = $1 ORDER BY round DESC LIMIT 1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let round: i32 = run.try_get("round")?;
        let status: String = production.try_get("status")?;
        let status = ProductionStatus::from_code(&status)
            .ok_or_else(|| Error::Internal(format!("unknown status {status:?}")))?;
        let step: String = production.try_get("step")?;
        let dry_run: bool = production.try_get("dry_run")?;
        let has_idea = production.try_get::<Option<i64>, _>("idea_id")?.is_some();
        let state = if has_idea {
            IdeaGateState::Chosen
        } else {
            match status {
                ProductionStatus::Waiting if step == Step::Idea.slug() => IdeaGateState::Waiting,
                ProductionStatus::Rejected => IdeaGateState::Rejected,
                ProductionStatus::Failed => IdeaGateState::Failed,
                _ => IdeaGateState::Researching,
            }
        };

        let sources = sqlx::query(
            "SELECT source, sources_read, error FROM research_sources \
             WHERE production_id = $1 AND round = $2 ORDER BY recorded_at, source",
        )
        .bind(id.get())
        .bind(round)
        .fetch_all(&self.pool)
        .await?;
        let stage: Option<String> = run.try_get("stage")?;
        let stage = stage.as_deref();
        let stalled = state == IdeaGateState::Failed;
        // The stage a run is at: running, or where it failed.
        let active = |slug: &str| match (stage == Some(slug), stalled) {
            (true, false) => StageState::Running,
            (true, true) => StageState::Failed,
            (false, _) => StageState::Pending,
        };
        let providers = if dry_run {
            &self.dry_run_providers
        } else {
            &self.providers
        };
        let mut kinds: Vec<TrendSourceKind> = providers
            .trends
            .iter()
            .map(|source| source.kind())
            .collect();
        for row in &sources {
            let slug: String = row.try_get("source")?;
            if let Some(kind) = TrendSourceKind::from_slug(&slug)
                && !kinds.contains(&kind)
            {
                kinds.push(kind);
            }
        }
        let mut stages = Vec::new();
        for kind in kinds {
            let recorded = sources.iter().find(|row| {
                row.try_get::<String, _>("source").ok().as_deref() == Some(kind.slug())
            });
            stages.push(match recorded {
                Some(row) => {
                    let error: Option<String> = row.try_get("error")?;
                    let read: i32 = row.try_get("sources_read")?;
                    ResearchStage {
                        kind: ResearchStageKind::Source(kind),
                        state: if error.is_some() {
                            StageState::Failed
                        } else {
                            StageState::Done
                        },
                        count: error.is_none().then(|| u32::try_from(read).unwrap_or(0)),
                        error,
                    }
                }
                None => ResearchStage {
                    kind: ResearchStageKind::Source(kind),
                    state: active(kind.slug()),
                    count: None,
                    error: None,
                },
            });
        }
        let past_videos: Option<i32> = run.try_get("past_videos")?;
        let finished = stage == Some(pipeline::STAGE_DONE);
        let composing = stage == Some(pipeline::STAGE_COMPOSING);
        let scored = finished || composing;
        stages.push(ResearchStage {
            kind: ResearchStageKind::Scoring,
            state: if scored {
                StageState::Done
            } else {
                active(pipeline::STAGE_SCORING)
            },
            count: past_videos.map(|count| u32::try_from(count).unwrap_or(0)),
            error: None,
        });

        let rows = sqlx::query(
            "SELECT id, text, angle, source_label, trend_score, niche_fit_score, novelty_score, \
             evidence, reasoning, edited, state FROM ideas \
             WHERE production_id = $1 AND research_round = $2 ORDER BY id",
        )
        .bind(id.get())
        .bind(round)
        .fetch_all(&self.pool)
        .await?;
        let mut ideas = Vec::with_capacity(rows.len());
        for row in &rows {
            let state: Option<String> = row.try_get("state")?;
            let score = |column: &str| -> Result<u8, sqlx::Error> {
                let score: Option<i16> = row.try_get(column)?;
                Ok(u8::try_from(score.unwrap_or(0)).unwrap_or(0))
            };
            let (trend, niche_fit, novelty) = (
                score("trend_score")?,
                score("niche_fit_score")?,
                score("novelty_score")?,
            );
            let evidence: serde_json::Value = row.try_get("evidence")?;
            ideas.push(ResearchedIdea {
                id: IdeaId(row.try_get("id")?),
                title: row.try_get("text")?,
                angle: row.try_get("angle")?,
                source_label: row.try_get("source_label")?,
                trend,
                niche_fit,
                novelty,
                score: pipeline::total_score(trend, niche_fit, novelty),
                evidence: evidence
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(evidence_from_json)
                    .collect(),
                reasoning: row.try_get("reasoning")?,
                edited: row.try_get("edited")?,
                chosen: state.as_deref() == Some("chosen"),
            });
        }
        ideas.sort_by_key(|idea| std::cmp::Reverse(idea.score));
        stages.push(ResearchStage {
            kind: ResearchStageKind::Composing,
            state: if finished {
                StageState::Done
            } else {
                active(pipeline::STAGE_COMPOSING)
            },
            count: finished.then(|| u32::try_from(ideas.len()).unwrap_or(0)),
            error: None,
        });
        let discarded: Option<i32> = run.try_get("discarded")?;
        let threshold: i16 = production.try_get("novelty_threshold")?;
        Ok(Some(IdeaGate {
            production: id,
            niche_name: production.try_get("niche_name")?,
            dry_run,
            state,
            round: u32::try_from(round).unwrap_or(0),
            guidance: run.try_get("guidance")?,
            stages,
            ideas,
            discarded: u32::try_from(discarded.unwrap_or(0)).unwrap_or(0),
            novelty_threshold: u8::try_from(threshold).unwrap_or(0),
            started_at: run.try_get("started_at")?,
            researched_at: run.try_get("finished_at")?,
            error: if stalled {
                production.try_get("error")?
            } else {
                None
            },
        }))
    }

    /// Chooses the Idea `idea` for the Production `id`, which waits at the
    /// Idea Gate: the Production moves on to its Story.
    pub async fn choose_idea(&self, id: ProductionId, idea: IdeaId) -> Result<(), IdeaGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let round = lock_at_gate(&mut tx, id).await?;
        let title: Option<String> = sqlx::query_scalar(
            "UPDATE ideas SET state = 'chosen' WHERE id = $1 AND production_id = $2 \
             AND research_round = $3 AND state = 'proposed' RETURNING text",
        )
        .bind(idea.0)
        .bind(id.get())
        .bind(round)
        .fetch_optional(&mut *tx)
        .await?;
        let title = title.ok_or(IdeaGateError::IdeaNotFound)?;
        sqlx::query("UPDATE productions SET idea_id = $2 WHERE id = $1")
            .bind(id.get())
            .bind(idea.0)
            .execute(&mut *tx)
            .await?;
        pipeline::pass_gate(
            &mut tx,
            id,
            Gate::Idea,
            &format!("Idea dipilih: {title}"),
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Rewords the Idea `idea` the Production `id` offers at the Idea Gate.
    /// Its scores and Trend Evidence stay.
    pub async fn edit_idea(
        &self,
        id: ProductionId,
        idea: IdeaId,
        edit: IdeaEdit,
    ) -> Result<(), IdeaGateError> {
        let title = edit.title.trim();
        if title.is_empty() {
            return Err(IdeaGateError::TitleMissing);
        }
        let mut tx = self.pool.begin().await?;
        let round = lock_at_gate(&mut tx, id).await?;
        let updated = sqlx::query(
            "UPDATE ideas SET text = $4, angle = $5, edited = true WHERE id = $1 \
             AND production_id = $2 AND research_round = $3 AND state = 'proposed'",
        )
        .bind(idea.0)
        .bind(id.get())
        .bind(round)
        .bind(title)
        .bind(edit.angle.trim())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(IdeaGateError::IdeaNotFound);
        }
        tx.commit().await?;
        Ok(())
    }

    /// Rejects every Idea the Production `id` offers and researches again,
    /// steered by the Operator's `guidance`. The rejected Ideas are not
    /// proposed again.
    pub async fn research_again(
        &self,
        id: ProductionId,
        guidance: Option<&str>,
    ) -> Result<(), IdeaGateError> {
        let guidance = guidance.map(str::trim).filter(|text| !text.is_empty());
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        lock_at_gate(&mut tx, id).await?;
        reject_offered(&mut tx, id).await?;
        pipeline::begin_research(&mut tx, id, guidance, now).await?;
        sqlx::query("UPDATE productions SET status = 'queued', updated_at = $2 WHERE id = $1")
            .bind(id.get())
            .bind(now)
            .execute(&mut *tx)
            .await?;
        pipeline::set_step_state(
            &mut tx,
            id,
            Step::Idea,
            StepState::Running,
            Some("Riset ulang"),
            now,
        )
        .await?;
        let message = match guidance {
            Some(guidance) => format!("Semua Idea ditolak · riset ulang: {guidance}"),
            None => "Semua Idea ditolak · riset ulang".to_owned(),
        };
        pipeline::log_event(&mut tx, id, Step::Idea, &message, now).await?;
        queue::Queue::enqueue(&mut tx, &pipeline::advance_job(id, Step::Idea, now)).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Rejects every Idea the Production `id` offers and ends it there.
    pub async fn reject_ideas(&self, id: ProductionId) -> Result<(), IdeaGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        lock_at_gate(&mut tx, id).await?;
        reject_offered(&mut tx, id).await?;
        sqlx::query(
            "UPDATE productions SET status = 'rejected', updated_at = $2, finished_at = $2 \
             WHERE id = $1",
        )
        .bind(id.get())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        pipeline::set_step_state(
            &mut tx,
            id,
            Step::Idea,
            StepState::Failed,
            Some("Idea ditolak"),
            now,
        )
        .await?;
        pipeline::log_event(
            &mut tx,
            id,
            Step::Idea,
            "Semua Idea ditolak · Produksi dihentikan",
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Locks the Production `id`, which must wait at the Idea Gate without an
/// Idea, and returns its current research run.
async fn lock_at_gate(tx: &mut PgConnection, id: ProductionId) -> Result<i32, IdeaGateError> {
    let row = sqlx::query("SELECT status, step, idea_id FROM productions WHERE id = $1 FOR UPDATE")
        .bind(id.get())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(IdeaGateError::NotFound)?;
    let status: String = row.try_get("status")?;
    let step: String = row.try_get("step")?;
    let idea: Option<i64> = row.try_get("idea_id")?;
    if status != ProductionStatus::Waiting.code() || step != Step::Idea.slug() || idea.is_some() {
        return Err(IdeaGateError::NotWaiting);
    }
    let round: Option<i32> =
        sqlx::query_scalar("SELECT MAX(round) FROM idea_research WHERE production_id = $1")
            .bind(id.get())
            .fetch_one(&mut *tx)
            .await?;
    round.ok_or(IdeaGateError::NotWaiting)
}

async fn reject_offered(tx: &mut PgConnection, id: ProductionId) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ideas SET state = 'rejected' WHERE production_id = $1 AND state = 'proposed'",
    )
    .bind(id.get())
    .execute(tx)
    .await?;
    Ok(())
}

fn evidence_from_json(value: &serde_json::Value) -> Option<Evidence> {
    Some(Evidence {
        kind: SignalKind::from_slug(value.get("kind")?.as_str()?).unwrap_or(SignalKind::Web),
        text: value.get("text")?.as_str()?.to_owned(),
        url: value
            .get("url")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
    })
}
