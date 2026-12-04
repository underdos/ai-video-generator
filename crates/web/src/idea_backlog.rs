//! The Idea Backlog from the browser: the server functions behind the
//! *Cadangan Ide* page (S2-03) and the plain data they exchange. Studio
//! decides; this module only translates.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The Idea Backlog page.
pub const IDEA_BACKLOG_PATH: &str = "/cadangan-ide";

/// One row of the backlog table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklogRowView {
    pub id: i64,
    pub title: String,
    pub niche_name: String,
    pub score: u8,
    pub source: String,
    /// `6 hari lagi`, `5 jam lagi`, `Kedaluwarsa`
    pub expiry: String,
    /// Share of its time in the backlog left, 0–100.
    pub percent: u32,
    /// A day or less left, or expired.
    pub urgent: bool,
    pub expired: bool,
}

/// The *Cadangan Ide* page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklogView {
    /// Every Niche, for the filter: `(id, name)`.
    pub niches: Vec<(i64, String)>,
    /// `12 Idea aktif · 3 kedaluwarsa minggu ini`
    pub summary: String,
    pub rows: Vec<BacklogRowView>,
}

/// What became of *Produksi* or *Buang* on a backlog Idea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BacklogOutcome {
    /// A Production of the Idea started.
    Started {
        id: i64,
    },
    Discarded,
    /// The Idea expired before it could be produced.
    Expired,
    /// The Idea is no longer in the backlog.
    Gone,
}

/// The page: `POST /api/idea-backlog/load`. `niche` narrows it to one Niche.
#[server(endpoint = "idea-backlog/load")]
pub async fn load_idea_backlog(niche: Option<i64>) -> Result<BacklogView, ServerFnError> {
    let studio = studio()?;
    let backlog = studio
        .idea_backlog(niche.map(studio::NicheId::from))
        .await
        .map_err(internal)?;
    let niches = studio.niches().await.map_err(internal)?;
    Ok(convert::page(&backlog, &niches))
}

/// *Produksi*: `POST /api/idea-backlog/produce`, form `id`.
#[server(endpoint = "idea-backlog/produce")]
pub async fn produce_backlog_idea(id: i64) -> Result<BacklogOutcome, ServerFnError> {
    use studio::BacklogError;

    match studio()?
        .start_from_backlog(studio::IdeaId::from(id), false)
        .await
    {
        Ok(production) => Ok(BacklogOutcome::Started {
            id: production.get(),
        }),
        Err(BacklogError::Expired) => Ok(BacklogOutcome::Expired),
        Err(BacklogError::NotInBacklog) => Ok(BacklogOutcome::Gone),
        Err(BacklogError::Studio(error)) => Err(internal(error)),
    }
}

/// *Buang*: `POST /api/idea-backlog/discard`, form `id`.
#[server(endpoint = "idea-backlog/discard")]
pub async fn discard_backlog_idea(id: i64) -> Result<BacklogOutcome, ServerFnError> {
    use studio::BacklogError;

    match studio()?
        .discard_backlog_idea(studio::IdeaId::from(id))
        .await
    {
        Ok(()) => Ok(BacklogOutcome::Discarded),
        Err(BacklogError::Expired | BacklogError::NotInBacklog) => Ok(BacklogOutcome::Gone),
        Err(BacklogError::Studio(error)) => Err(internal(error)),
    }
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "idea backlog request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's backlog and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{BacklogIdea, Niche};
    use time::Duration;

    use super::{BacklogRowView, BacklogView};

    /// `6 hari lagi` (days started count whole), or `5 jam lagi` under a day.
    fn expiry(remaining: Duration) -> String {
        let up_to = |unit: Duration| {
            let units = remaining.whole_seconds() / unit.whole_seconds();
            if remaining.whole_seconds() % unit.whole_seconds() == 0 {
                units
            } else {
                units + 1
            }
        };
        if remaining >= Duration::DAY {
            format!("{} hari lagi", up_to(Duration::DAY))
        } else {
            format!("{} jam lagi", up_to(Duration::HOUR).max(1))
        }
    }

    fn row(idea: &BacklogIdea) -> BacklogRowView {
        let lifetime = idea.lifetime.whole_seconds().max(1);
        let left = idea.remaining.whole_seconds().clamp(0, lifetime);
        BacklogRowView {
            id: idea.id.get(),
            title: idea.title.clone(),
            niche_name: idea.niche_name.clone(),
            score: idea.score,
            source: idea.source_label.clone(),
            expiry: if idea.expired {
                "Kedaluwarsa".to_owned()
            } else {
                expiry(idea.remaining)
            },
            percent: u32::try_from(left * 100 / lifetime).unwrap_or(0),
            urgent: idea.expired || idea.remaining <= Duration::DAY,
            expired: idea.expired,
        }
    }

    pub fn page(backlog: &[BacklogIdea], niches: &[Niche]) -> BacklogView {
        let expired = backlog.iter().filter(|idea| idea.expired).count();
        BacklogView {
            niches: niches
                .iter()
                .map(|niche| (niche.id.get(), niche.settings.name.clone()))
                .collect(),
            summary: format!(
                "{} Idea aktif · {expired} kedaluwarsa minggu ini",
                backlog.len() - expired
            ),
            rows: backlog.iter().map(row).collect(),
        }
    }
}
