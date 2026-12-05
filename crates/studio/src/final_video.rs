//! The delivered Final Video and its Publish Kit (US 81, 83–85, 96): what
//! the Operator plays, copies, and downloads once a Production is done,
//! which thumbnail goes with it, what each step cost, and how long the
//! Working Files are kept.

use std::time::Duration;

use ledger::Ledger;
use sqlx::Row;
use time::OffsetDateTime;

use crate::pipeline::{self, PUBLISH_KIT_FILE, Step, THUMBNAIL_PREFIX};
use crate::{AspectRatio, Cost, Error, NicheId, ProductionId, ProductionStatus, Studio};

/// How long Working Files are kept after the Final Video is made, unless
/// [`Studio::with_working_files_retention`] says otherwise.
pub const DEFAULT_WORKING_FILES_RETENTION: time::Duration = time::Duration::days(14);

/// A file the Operator can download: an asset key of the Production (see
/// [`Studio::production_asset`]) and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveredFile {
    pub key: String,
    pub bytes: u64,
}

/// One thumbnail the Operator can choose for the Publish Kit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailOption {
    pub file: DeliveredFile,
    pub chosen: bool,
}

/// The upload copy and thumbnail that come with a Final Video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishKit {
    pub title: String,
    pub description: String,
    /// Without the leading `#`.
    pub hashtags: Vec<String>,
    /// The options, in Story order; exactly one is chosen.
    pub thumbnails: Vec<ThumbnailOption>,
    /// The Publish Kit as a text file, with the AI-label reminder.
    pub file: DeliveredFile,
}

impl PublishKit {
    /// The thumbnail the Operator chose (the first option until they pick
    /// another).
    ///
    /// # Panics
    /// If the Publish Kit has no thumbnail options, which a delivered one
    /// always has.
    pub fn thumbnail(&self) -> &ThumbnailOption {
        self.thumbnails
            .iter()
            .find(|option| option.chosen)
            .expect("a delivered Publish Kit has a chosen thumbnail")
    }
}

/// What one pipeline step cost, from the spending ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepCost {
    pub step: Step,
    pub cost: Cost,
}

/// A Production's spending, per pipeline step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostBreakdown {
    /// The steps that charged anything, in pipeline order.
    pub per_step: Vec<StepCost>,
    pub total: Cost,
}

/// A finished Production's Final Video with its Publish Kit.
#[derive(Debug, Clone, PartialEq)]
pub struct FinalVideo {
    pub production: ProductionId,
    pub niche: NicheId,
    /// The Final Video file (MP4).
    pub video: DeliveredFile,
    pub aspect_ratio: AspectRatio,
    pub width: u32,
    pub height: u32,
    /// Frames per second, rounded.
    pub fps: u32,
    pub duration: Duration,
    /// Whether the Niche burns Captions in.
    pub captions: bool,
    pub publish_kit: PublishKit,
    pub cost: CostBreakdown,
    /// When the Final Video was made.
    pub made_at: OffsetDateTime,
    /// How long Working Files are kept after the Final Video is made.
    pub working_files_retention: time::Duration,
    /// Until when the Working Files are kept; the Final Video and Publish
    /// Kit are kept forever.
    pub working_files_until: OffsetDateTime,
    /// When the Working Files were deleted, once the retention passed.
    pub working_files_deleted_at: Option<OffsetDateTime>,
    /// Whether the Production can still be reopened: its Working Files are
    /// kept and the retention has not passed.
    pub reopenable: bool,
}

/// Why a thumbnail could not be chosen.
#[derive(Debug, thiserror::Error)]
pub enum ThumbnailError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production has no Publish Kit yet")]
    NotReady,
    #[error("that is not one of the Publish Kit's thumbnail options")]
    UnknownThumbnail,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for ThumbnailError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl Studio {
    /// Keeps Working Files for `retention` after the Final Video is made
    /// (see [`Studio::delete_expired_working_files`]).
    pub fn with_working_files_retention(mut self, retention: time::Duration) -> Self {
        self.working_files_retention = retention;
        self
    }

    /// The Final Video and Publish Kit of the Production `id`, once it is
    /// done; `None` before that or when it does not exist.
    pub async fn final_video(&self, id: ProductionId) -> Result<Option<FinalVideo>, Error> {
        let Some(production) = sqlx::query(
            "SELECT p.niche_id, p.status, p.aspect_ratio, k.title, k.description, k.hashtags, \
             k.thumbnail, a.bytes, a.created_at, p.working_files_deleted_at FROM productions p \
             JOIN publish_kits k ON k.production_id = p.id \
             JOIN production_assets a ON a.production_id = p.id AND a.key = $2 \
             WHERE p.id = $1",
        )
        .bind(id.get())
        .bind(pipeline::FINAL_VIDEO)
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let status: String = production.try_get("status")?;
        if ProductionStatus::from_code(&status) != Some(ProductionStatus::Done) {
            return Ok(None);
        }

        let files = self.delivered_files(id).await?;
        let file = |key: &str| {
            files
                .iter()
                .find(|file| file.key == key)
                .cloned()
                .ok_or_else(|| Error::Internal(format!("Production {} has no {key}", id.get())))
        };
        let chosen: Option<String> = production.try_get("thumbnail")?;
        let options: Vec<&DeliveredFile> = files
            .iter()
            .filter(|file| file.key.starts_with(THUMBNAIL_PREFIX))
            .collect();
        let chosen = chosen
            .filter(|key| options.iter().any(|option| option.key == *key))
            .or_else(|| options.first().map(|option| option.key.clone()));
        let thumbnails = options
            .into_iter()
            .map(|option| ThumbnailOption {
                chosen: chosen.as_deref() == Some(option.key.as_str()),
                file: option.clone(),
            })
            .collect();

        let video = file(pipeline::FINAL_VIDEO)?;
        let probe = self
            .compositor
            .probe(&self.assets.path(id, &video.key))
            .await
            .map_err(|error| Error::Internal(format!("cannot probe the Final Video: {error}")))?;
        let niche = NicheId::from(production.try_get::<i64, _>("niche_id")?);
        let captions = self
            .niche(niche)
            .await?
            .is_some_and(|niche| niche.style.captions);
        let aspect_ratio: String = production.try_get("aspect_ratio")?;
        let made_at: OffsetDateTime = production.try_get("created_at")?;
        let working_files_until = made_at + self.working_files_retention;
        let working_files_deleted_at: Option<OffsetDateTime> =
            production.try_get("working_files_deleted_at")?;
        Ok(Some(FinalVideo {
            production: id,
            niche,
            video,
            aspect_ratio: aspect_ratio
                .parse()
                .map_err(|_| Error::Internal(format!("bad aspect ratio {aspect_ratio:?}")))?,
            width: probe.width,
            height: probe.height,
            fps: probe.fps.round() as u32,
            duration: probe.duration,
            captions,
            publish_kit: PublishKit {
                title: production.try_get("title")?,
                description: production.try_get("description")?,
                hashtags: production.try_get("hashtags")?,
                thumbnails,
                file: file(PUBLISH_KIT_FILE)?,
            },
            cost: self.cost_breakdown(id).await?,
            made_at,
            working_files_retention: self.working_files_retention,
            working_files_until,
            working_files_deleted_at,
            reopenable: working_files_deleted_at.is_none()
                && self.clock.now() < working_files_until,
        }))
    }

    /// Makes `key`, one of the Publish Kit's thumbnail options, the
    /// thumbnail of the Production `id`.
    pub async fn choose_thumbnail(
        &self,
        id: ProductionId,
        key: &str,
    ) -> Result<(), ThumbnailError> {
        let status: Option<(String, bool)> = sqlx::query_as(
            "SELECT p.status, EXISTS (SELECT 1 FROM publish_kits k WHERE k.production_id = p.id) \
             FROM productions p WHERE p.id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?;
        let Some((status, has_kit)) = status else {
            return Err(ThumbnailError::ProductionNotFound);
        };
        if !has_kit || ProductionStatus::from_code(&status) != Some(ProductionStatus::Done) {
            return Err(ThumbnailError::NotReady);
        }
        if !key.starts_with(THUMBNAIL_PREFIX) || self.production_asset(id, key).await?.is_none() {
            return Err(ThumbnailError::UnknownThumbnail);
        }
        sqlx::query("UPDATE publish_kits SET thumbnail = $2 WHERE production_id = $1")
            .bind(id.get())
            .bind(key)
            .execute(&self.pool)
            .await?;
        tracing::info!(production = id.get(), thumbnail = key, "thumbnail chosen");
        Ok(())
    }

    /// The Production's Final (kept forever) files, by key.
    async fn delivered_files(&self, id: ProductionId) -> Result<Vec<DeliveredFile>, Error> {
        let rows = sqlx::query(
            "SELECT key, bytes FROM production_assets \
             WHERE production_id = $1 AND kind = 'final' ORDER BY key",
        )
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let bytes: i64 = row.try_get("bytes")?;
                Ok(DeliveredFile {
                    key: row.try_get("key")?,
                    bytes: u64::try_from(bytes).unwrap_or(0),
                })
            })
            .collect()
    }

    /// The Production's spending per pipeline step, from the ledger.
    async fn cost_breakdown(&self, id: ProductionId) -> Result<CostBreakdown, Error> {
        let mut per_step = Ledger::new(self.pool.clone())
            .production_totals_by_step(id.get())
            .await?
            .into_iter()
            .map(|(slug, cost)| {
                Step::from_slug(&slug)
                    .map(|step| StepCost { step, cost })
                    .ok_or_else(|| Error::Internal(format!("unknown step {slug:?}")))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        per_step.sort_by_key(|entry| Step::ALL.iter().position(|step| *step == entry.step));
        Ok(CostBreakdown {
            total: per_step.iter().map(|entry| entry.cost).sum(),
            per_step,
        })
    }
}
