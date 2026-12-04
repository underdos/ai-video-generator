//! The Background Music half of the Niche Editor's *Musik & SFX* tab
//! (US 76-78): where a Niche's music comes from, and how far it is lowered
//! while a Line is spoken.

use providers::music::ElevenLabsMusic;
use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::{Error, Format, NicheId, NicheProblem, ProductionId, SaveNicheError, Studio};

pub use compositor::Ducking;

/// Where a Niche's Background Music comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicMode {
    /// Generated for the Story's mood; picked from the music library when
    /// generation is unavailable or refuses (US 76, 77).
    #[default]
    GeneratedOrLibrary,
    /// Generated only: when generation fails, the Production fails at the
    /// music step and waits for the Operator to retry it.
    Generated,
    /// Picked from the music library by mood, never generated (nothing is
    /// charged).
    Library,
}

impl MusicMode {
    fn slug(self) -> &'static str {
        match self {
            MusicMode::GeneratedOrLibrary => "generated_or_library",
            MusicMode::Generated => "generated",
            MusicMode::Library => "library",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "generated_or_library" => Some(MusicMode::GeneratedOrLibrary),
            "generated" => Some(MusicMode::Generated),
            "library" => Some(MusicMode::Library),
            _ => None,
        }
    }

    /// Whether music is generated (before any fallback).
    pub fn generates(self) -> bool {
        self != MusicMode::Library
    }
}

/// The least the music can be lowered under a Line, in dB.
pub const MIN_DUCKING_DB: u8 = 6;
/// The most the music can be lowered under a Line, in dB.
pub const MAX_DUCKING_DB: u8 = 30;

/// Everything the Operator sets about a Niche's Background Music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MusicSettings {
    pub source: MusicMode,
    /// How far the music is lowered while a Line is spoken.
    pub ducking: Ducking,
}

/// Where one Production's Background Music came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicOrigin {
    Generated,
    Library,
}

/// The Background Music of a Niche's most recent Production that has any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatestMusic {
    pub production: ProductionId,
    /// The music's asset key in that Production.
    pub key: String,
    /// The Story's mood.
    pub mood: String,
    /// `None` for music made before origins were recorded.
    pub origin: Option<MusicOrigin>,
}

/// What generated music costs for a video of `format`'s length, at the
/// list price.
pub fn generated_music_cost(format: Format) -> crate::Cost {
    let duration_ms = format.duration_seconds.saturating_mul(1000);
    ElevenLabsMusic::price(ElevenLabsMusic::PRICE_PER_MINUTE, duration_ms)
}

/// The `niches` columns [`music_from_row`] reads.
pub(crate) const MUSIC_COLUMNS: &str = "music_source, music_ducking_db";

impl Studio {
    /// Replaces the Background Music settings of the Niche `id`.
    /// Productions follow them from their next step on.
    pub async fn edit_music_settings(
        &self,
        id: NicheId,
        settings: MusicSettings,
    ) -> Result<(), SaveNicheError> {
        let mut problems = Vec::new();
        if !(MIN_DUCKING_DB..=MAX_DUCKING_DB).contains(&settings.ducking.decibels()) {
            problems.push(NicheProblem::DuckingOutOfRange {
                min_db: MIN_DUCKING_DB,
                max_db: MAX_DUCKING_DB,
            });
        }
        if settings.source == MusicMode::Library {
            let folder: Option<Option<String>> =
                sqlx::query_scalar("SELECT music_folder FROM niches WHERE id = $1")
                    .bind(id.get())
                    .fetch_optional(&self.pool)
                    .await?;
            match folder {
                None => return Err(SaveNicheError::NotFound),
                Some(None) => problems.push(NicheProblem::MusicLibraryMissing),
                Some(Some(_)) => {}
            }
        }
        if !problems.is_empty() {
            return Err(SaveNicheError::Invalid(problems));
        }
        let updated = sqlx::query(
            "UPDATE niches SET music_source = $2, music_ducking_db = $3, updated_at = $4 \
             WHERE id = $1",
        )
        .bind(id.get())
        .bind(settings.source.slug())
        .bind(i16::from(settings.ducking.decibels()))
        .bind(self.clock.now())
        .execute(&self.pool)
        .await?
        .rows_affected();
        if updated == 0 {
            return Err(SaveNicheError::NotFound);
        }
        Ok(())
    }

    /// The Background Music of the Niche's most recent Production that
    /// has music, for the Operator to listen to.
    pub async fn latest_music(&self, niche: NicheId) -> Result<Option<LatestMusic>, Error> {
        let row = sqlx::query(
            "SELECT s.production_id, s.music_asset, s.mood, s.music_source \
             FROM stories s JOIN productions p ON p.id = s.production_id \
             WHERE p.niche_id = $1 AND s.music_asset IS NOT NULL \
             ORDER BY s.production_id DESC LIMIT 1",
        )
        .bind(niche.get())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let origin: Option<String> = row.try_get("music_source")?;
        Ok(Some(LatestMusic {
            production: ProductionId::from(row.try_get::<i64, _>("production_id")?),
            key: row.try_get("music_asset")?,
            mood: row.try_get("mood")?,
            origin: origin.as_deref().and_then(|origin| match origin {
                "generated" => Some(MusicOrigin::Generated),
                "library" => Some(MusicOrigin::Library),
                _ => None,
            }),
        }))
    }
}

pub(crate) fn music_from_row(row: &PgRow) -> Result<MusicSettings, Error> {
    let source: String = row.try_get("music_source")?;
    let decibels: i16 = row.try_get("music_ducking_db")?;
    Ok(MusicSettings {
        source: MusicMode::from_slug(&source)
            .ok_or_else(|| Error::Internal(format!("unknown music source {source:?}")))?,
        ducking: u8::try_from(decibels)
            .map(Ducking::decibels_down)
            .unwrap_or_default(),
    })
}

/// The slug stored in `stories.music_source`.
pub(crate) fn origin_slug(origin: MusicOrigin) -> &'static str {
    match origin {
        MusicOrigin::Generated => "generated",
        MusicOrigin::Library => "library",
    }
}
