//! The Idea Backlog (US 29–31): the researched Ideas not chosen when an
//! Idea Gate passed (by the Operator or by Autopilot) stay in their Niche's
//! backlog for the Niche's `idea_backlog_days`. The Operator starts a
//! Production from one, which skips research and the Idea Gate, or discards
//! it. Expiry is a time on each entry compared with Studio's clock, so
//! nothing has to run for an entry to expire.

use sqlx::{PgConnection, Row};
use time::{Duration, OffsetDateTime};

use crate::pipeline;
use crate::productions::{NewProduction, insert_production};
use crate::{Error, IdeaId, NicheId, ProductionId, Studio};

/// How long an expired Idea is still listed (greyed out) before it drops
/// off the backlog.
pub const EXPIRED_BACKLOG_SHOWN_FOR: Duration = Duration::days(7);

/// An Idea in the Idea Backlog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BacklogIdea {
    pub id: IdeaId,
    pub niche: NicheId,
    pub niche_name: String,
    pub title: String,
    pub angle: String,
    /// Where it trends, e.g. `YouTube`.
    pub source_label: String,
    /// The mean of its trend, Niche fit, and Novelty scores.
    pub score: u8,
    /// When it entered the backlog.
    pub shelved_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    /// How long it stays in the backlog in all.
    pub lifetime: Duration,
    /// Time left until it expires; zero once expired.
    pub remaining: Duration,
    /// It can no longer be produced.
    pub expired: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum BacklogError {
    /// No such Idea in the Idea Backlog: it was produced, discarded, or
    /// never left unchosen at an Idea Gate.
    #[error("the Idea is not in the Idea Backlog")]
    NotInBacklog,
    #[error("the Idea expired in the Idea Backlog")]
    Expired,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for BacklogError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl Studio {
    /// The Idea Backlog of `niche`, or of every Niche: Ideas with the most
    /// time left first (the higher score first among equals), then the ones
    /// that expired within [`EXPIRED_BACKLOG_SHOWN_FOR`].
    pub async fn idea_backlog(&self, niche: Option<NicheId>) -> Result<Vec<BacklogIdea>, Error> {
        let now = self.clock.now();
        let rows = sqlx::query(
            "SELECT i.id, i.niche_id, n.name AS niche_name, i.text, i.angle, i.source_label, \
             i.trend_score, i.niche_fit_score, i.novelty_score, i.backlog_from, i.backlog_until \
             FROM ideas i JOIN niches n ON n.id = i.niche_id \
             WHERE i.state = 'proposed' AND i.backlog_until >= $1 \
             AND ($2::BIGINT IS NULL OR i.niche_id = $2) ORDER BY i.id",
        )
        .bind(now - EXPIRED_BACKLOG_SHOWN_FOR)
        .bind(niche.map(NicheId::get))
        .fetch_all(&self.pool)
        .await?;
        let mut backlog = Vec::with_capacity(rows.len());
        for row in &rows {
            let score = |column: &str| -> Result<u8, sqlx::Error> {
                let score: Option<i16> = row.try_get(column)?;
                Ok(u8::try_from(score.unwrap_or(0)).unwrap_or(0))
            };
            let shelved_at: OffsetDateTime = row.try_get("backlog_from")?;
            let expires_at: OffsetDateTime = row.try_get("backlog_until")?;
            backlog.push(BacklogIdea {
                id: IdeaId::from(row.try_get::<i64, _>("id")?),
                niche: NicheId::from(row.try_get::<i64, _>("niche_id")?),
                niche_name: row.try_get("niche_name")?,
                title: row.try_get("text")?,
                angle: row.try_get("angle")?,
                source_label: row.try_get("source_label")?,
                score: pipeline::total_score(
                    score("trend_score")?,
                    score("niche_fit_score")?,
                    score("novelty_score")?,
                ),
                shelved_at,
                expires_at,
                lifetime: expires_at - shelved_at,
                remaining: (expires_at - now).max(Duration::ZERO),
                expired: expires_at <= now,
            });
        }
        backlog.sort_by(|a, b| {
            a.expired
                .cmp(&b.expired)
                .then(b.expires_at.cmp(&a.expires_at))
                .then(b.score.cmp(&a.score))
                .then(a.id.cmp(&b.id))
        });
        Ok(backlog)
    }

    /// Starts a Production of the backlog Idea `idea` in its Niche, with the
    /// Niche's Format and Video Budget. The Idea leaves the backlog, and the
    /// Production goes straight to its Story.
    pub async fn start_from_backlog(
        &self,
        idea: IdeaId,
        dry_run: bool,
    ) -> Result<ProductionId, BacklogError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let niche = take_from_backlog(&mut tx, idea, now).await?;
        let niche = self
            .niche(niche)
            .await?
            .ok_or_else(|| Error::Internal("the Idea's Niche is gone".into()))?;
        sqlx::query("UPDATE ideas SET state = 'started' WHERE id = $1")
            .bind(idea.get())
            .execute(&mut *tx)
            .await?;
        let message = if dry_run {
            "Produksi dimulai · dari Cadangan Ide · Dry Run"
        } else {
            "Produksi dimulai · dari Cadangan Ide"
        };
        let new = NewProduction {
            niche: niche.id,
            idea: Some(idea.get()),
            format: niche.settings.format,
            video_budget: niche.settings.video_budget,
            narrator_voice: None,
            dry_run,
        };
        let id = insert_production(&mut tx, new, message, now).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Discards the backlog Idea `idea`, expired or not.
    pub async fn discard_backlog_idea(&self, idea: IdeaId) -> Result<(), BacklogError> {
        let discarded = sqlx::query(
            "UPDATE ideas SET state = 'discarded' WHERE id = $1 AND state = 'proposed' \
             AND backlog_until IS NOT NULL",
        )
        .bind(idea.get())
        .execute(&self.pool)
        .await?;
        if discarded.rows_affected() == 0 {
            return Err(BacklogError::NotInBacklog);
        }
        Ok(())
    }
}

/// Locks the backlog Idea `idea`, which must not have expired, and returns
/// its Niche.
async fn take_from_backlog(
    tx: &mut PgConnection,
    idea: IdeaId,
    now: OffsetDateTime,
) -> Result<NicheId, BacklogError> {
    let row = sqlx::query(
        "SELECT niche_id, backlog_until FROM ideas WHERE id = $1 AND state = 'proposed' \
         AND backlog_until IS NOT NULL FOR UPDATE",
    )
    .bind(idea.get())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(BacklogError::NotInBacklog)?;
    let until: OffsetDateTime = row.try_get("backlog_until")?;
    if until <= now {
        return Err(BacklogError::Expired);
    }
    Ok(NicheId::from(row.try_get::<i64, _>("niche_id")?))
}

/// Puts the Ideas the latest research run of `production` proposed and the
/// Idea Gate left unchosen into the Niche's Idea Backlog, for the Niche's
/// number of days from `now`. Call it when the Idea Gate passes.
pub(crate) async fn shelve_unchosen(
    tx: &mut PgConnection,
    production: ProductionId,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ideas i SET backlog_from = $2, \
         backlog_until = $2 + make_interval(days => n.idea_backlog_days) \
         FROM niches n WHERE n.id = i.niche_id AND i.production_id = $1 \
         AND i.state = 'proposed' AND i.research_round = \
         (SELECT MAX(round) FROM idea_research WHERE production_id = $1)",
    )
    .bind(production.get())
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}
