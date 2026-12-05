//! Where Productions keep their files: a directory on local disk (ADR-0003),
//! one sub-directory per Production (and one per Niche, for files a Niche
//! keeps across videos, such as Character References). Which files exist is recorded in
//! `production_assets` by the pipeline (see `pipeline::StepContext`); this
//! type only knows paths and bytes, so object storage can replace it later.

use std::path::{Path, PathBuf};

use crate::{NicheId, ProductionId};

/// Whether a file is a Working File (expires) or part of the delivered
/// Final Video and Publish Kit (kept forever).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Working,
    Final,
}

impl AssetKind {
    pub(crate) fn code(self) -> &'static str {
        match self {
            AssetKind::Working => "working",
            AssetKind::Final => "final",
        }
    }
}

/// The asset directory.
#[derive(Debug, Clone)]
pub struct AssetStore {
    root: PathBuf,
}

impl AssetStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The path of the asset `key` of `production`.
    pub(crate) fn path(&self, production: ProductionId, key: &str) -> PathBuf {
        self.root
            .join("productions")
            .join(production.get().to_string())
            .join(key)
    }

    /// The path of the file `key` a Niche keeps.
    pub(crate) fn niche_path(&self, niche: NicheId, key: &str) -> PathBuf {
        self.root
            .join("niches")
            .join(niche.get().to_string())
            .join(key)
    }

    /// Writes `bytes` as the asset `key`, replacing any earlier file. The
    /// file appears only once complete.
    pub(crate) async fn write(
        &self,
        production: ProductionId,
        key: &str,
        bytes: &[u8],
    ) -> std::io::Result<PathBuf> {
        let path = self.path(production, key);
        self.write_file(path, bytes).await
    }

    /// Writes `bytes` as the file `key` of `niche`, like [`Self::write`].
    pub(crate) async fn write_niche(
        &self,
        niche: NicheId,
        key: &str,
        bytes: &[u8],
    ) -> std::io::Result<PathBuf> {
        self.write_file(self.niche_path(niche, key), bytes).await
    }

    async fn write_file(&self, path: PathBuf, bytes: &[u8]) -> std::io::Result<PathBuf> {
        self.prepare(&path).await?;
        let partial = path.with_extension("partial");
        tokio::fs::write(&partial, bytes).await?;
        tokio::fs::rename(&partial, &path).await?;
        Ok(path)
    }

    /// Deletes every file of `production` except the assets `keep`, and the
    /// directories left empty. Returns how many files were deleted.
    pub(crate) async fn remove_all_but(
        &self,
        production: ProductionId,
        keep: Vec<String>,
    ) -> std::io::Result<usize> {
        let root = self
            .root
            .join("productions")
            .join(production.get().to_string());
        let keep: Vec<PathBuf> = keep.iter().map(|key| root.join(key)).collect();
        tokio::task::spawn_blocking(move || remove_all_but(&root, &keep))
            .await
            .map_err(std::io::Error::other)?
    }

    /// Creates the directory an asset at `path` goes in.
    pub(crate) async fn prepare(&self, path: &Path) -> std::io::Result<()> {
        match path.parent() {
            Some(parent) => tokio::fs::create_dir_all(parent).await,
            None => Ok(()),
        }
    }
}

/// Deletes the files below `dir` that are not in `keep`, then `dir` itself
/// if it is left empty. Returns how many files were deleted.
fn remove_all_but(dir: &Path, keep: &[PathBuf]) -> std::io::Result<usize> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut removed = 0;
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            removed += remove_all_but(&path, keep)?;
        } else if !keep.contains(&path) {
            std::fs::remove_file(&path)?;
            removed += 1;
        }
    }
    if std::fs::read_dir(dir)?.next().is_none() {
        std::fs::remove_dir(dir)?;
    }
    Ok(removed)
}
