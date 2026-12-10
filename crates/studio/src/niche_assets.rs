//! The Niche asset library for Coded Scenes (spec #75, #83, US 11-13): the
//! Operator's own logo, images and `.glb` models, each with a short
//! description. Claude is told the name, kind and description (never the
//! file); a Scene loads one as `./assets/<name>`, the renderer serves only the
//! assets the Scene names, and the Production records which ones those are,
//! which is what the delete warning reads.

use std::path::PathBuf;

use providers::writer::BriefAsset;
use renderer::SceneAsset;
use sqlx::Row;

use crate::{Error, NicheId, ProductionId, SceneId, Studio};

/// The largest asset file the Operator may upload.
pub const MAX_NICHE_ASSET_BYTES: usize = 20 * 1024 * 1024;

/// The longest description of an asset.
pub const MAX_ASSET_DESCRIPTION_CHARS: usize = 200;

/// Identifies a Niche asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NicheAssetId(i64);

impl NicheAssetId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for NicheAssetId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// What an asset is, as Claude is told: a logo, an image, a 3D model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NicheAssetKind {
    Logo,
    Image,
    Model,
}

impl NicheAssetKind {
    pub fn code(self) -> &'static str {
        match self {
            NicheAssetKind::Logo => "logo",
            NicheAssetKind::Image => "image",
            NicheAssetKind::Model => "model",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "logo" => Some(NicheAssetKind::Logo),
            "image" => Some(NicheAssetKind::Image),
            "model" => Some(NicheAssetKind::Model),
            _ => None,
        }
    }
}

/// An asset of a Niche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheAsset {
    pub id: NicheAssetId,
    pub niche: NicheId,
    /// What a Scene writes: `./assets/<name>`. Unique within the Niche.
    pub name: String,
    pub kind: NicheAssetKind,
    pub description: String,
    pub size_bytes: u64,
    /// The file's type, upper case, for the list: `PNG`, `JPG`, `SVG`, `GLB`.
    pub format: &'static str,
    /// A Production that has not finished (queued, running or waiting) has a
    /// Scene that names the asset.
    pub in_use: bool,
}

/// A file the Operator uploads.
#[derive(Debug, Clone)]
pub struct NicheAssetUpload {
    /// The name the browser sent; only its stem is kept.
    pub file_name: String,
    pub description: String,
    pub bytes: Vec<u8>,
}

/// What a delete did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetDeletion {
    Deleted,
    /// Unfinished Productions use the asset and the delete was not
    /// confirmed: nothing was deleted.
    InUse {
        productions: Vec<ProductionId>,
    },
}

/// Why an asset command was refused.
#[derive(Debug, thiserror::Error)]
pub enum NicheAssetError {
    #[error("the Niche does not exist")]
    NicheNotFound,
    #[error("the asset does not exist")]
    NotFound,
    #[error("the file is not a PNG, JPG, SVG or GLB")]
    Unsupported,
    #[error("the file is larger than {MAX_NICHE_ASSET_BYTES} bytes")]
    TooLarge,
    #[error("the asset has no description")]
    DescriptionMissing,
    #[error("the description is longer than {MAX_ASSET_DESCRIPTION_CHARS} characters")]
    DescriptionTooLong,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for NicheAssetError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl NicheAssetError {
    /// What the Operator reads, in Bahasa Indonesia.
    pub fn message(&self) -> String {
        match self {
            NicheAssetError::NicheNotFound => "Niche tidak ditemukan.".into(),
            NicheAssetError::NotFound => "Aset tidak ditemukan.".into(),
            NicheAssetError::Unsupported => {
                "Jenis file tidak didukung. Gunakan PNG, JPG, SVG, atau GLB.".into()
            }
            NicheAssetError::TooLarge => "File terlalu besar: maksimal 20 MB per file.".into(),
            NicheAssetError::DescriptionMissing => {
                "Tulis deskripsi singkat supaya Claude tahu kapan memakainya.".into()
            }
            NicheAssetError::DescriptionTooLong => format!(
                "Deskripsi terlalu panjang: maksimal {MAX_ASSET_DESCRIPTION_CHARS} karakter."
            ),
            NicheAssetError::Studio(_) => "Aset tidak bisa disimpan. Coba lagi.".into(),
        }
    }
}

/// A file type the library takes, found from the file's bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Png,
    Jpg,
    Svg,
    Glb,
}

impl Format {
    fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Format::Jpg)
        } else if bytes.starts_with(b"glTF") {
            Some(Format::Glb)
        } else if is_svg(bytes) {
            Some(Format::Svg)
        } else {
            None
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpg => "jpg",
            Format::Svg => "svg",
            Format::Glb => "glb",
        }
    }

    fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "png" => Some(Format::Png),
            "jpg" => Some(Format::Jpg),
            "svg" => Some(Format::Svg),
            "glb" => Some(Format::Glb),
            _ => None,
        }
    }
}

/// An SVG document: text that starts with a tag and has an `<svg` element
/// near its start.
fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with('<') && text.to_ascii_lowercase().contains("<svg")
}

/// The content type a Scene is served an asset with, from its name.
pub(crate) fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("png") => "image/png",
        Some("jpg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("glb") => "model/gltf-binary",
        _ => "application/octet-stream",
    }
}

/// A name a Scene can write without escaping: letters, digits, `-` and `_`
/// in the stem, and the extension of the file's real type.
fn safe_stem(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
    let mut out = String::new();
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(60).collect();
    let out = out.trim_matches('-').to_owned();
    if out.is_empty() { "aset".into() } else { out }
}

fn kind_of(format: Format, stem: &str) -> NicheAssetKind {
    if format == Format::Glb {
        NicheAssetKind::Model
    } else if stem.to_ascii_lowercase().contains("logo") {
        NicheAssetKind::Logo
    } else {
        NicheAssetKind::Image
    }
}

/// The names of `names` that `html` loads as `assets/<name>`.
pub(crate) fn names_in<'a>(html: &str, names: &'a [String]) -> Vec<&'a str> {
    let is_name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    names
        .iter()
        .map(String::as_str)
        .filter(|name| {
            let needle = format!("assets/{name}");
            html.match_indices(&needle).any(|(at, _)| {
                // `assets/logo.png`, not `assets/logo.png.bak` or `xassets/..`.
                let after = html[at + needle.len()..].chars().next();
                let before = html[..at].chars().next_back();
                !after.is_some_and(is_name_char) && !before.is_some_and(is_name_char)
            })
        })
        .collect()
}

const UNFINISHED: &str = "('queued', 'running', 'waiting')";

fn asset_from_row(row: &sqlx::postgres::PgRow) -> Result<NicheAsset, Error> {
    let name: String = row.try_get("name")?;
    let kind: String = row.try_get("kind")?;
    let format =
        Format::from_extension(name.rsplit('.').next().unwrap_or_default()).map_or("", |format| {
            match format {
                Format::Png => "PNG",
                Format::Jpg => "JPG",
                Format::Svg => "SVG",
                Format::Glb => "GLB",
            }
        });
    Ok(NicheAsset {
        id: row.try_get::<i64, _>("id")?.into(),
        niche: row.try_get::<i64, _>("niche_id")?.into(),
        kind: NicheAssetKind::from_code(&kind)
            .ok_or_else(|| Error::Internal(format!("unknown asset kind {kind}")))?,
        description: row.try_get("description")?,
        size_bytes: row.try_get::<i64, _>("size_bytes")?.max(0) as u64,
        format,
        in_use: row.try_get("in_use")?,
        name,
    })
}

fn select_assets(filter: &str) -> String {
    format!(
        "SELECT a.id, a.niche_id, a.name, a.kind, a.description, a.size_bytes, \
         EXISTS (SELECT 1 FROM scene_niche_assets sa \
                 JOIN scenes s ON s.id = sa.scene_id \
                 JOIN productions p ON p.id = s.production_id \
                 WHERE sa.asset_id = a.id AND p.status IN {UNFINISHED}) AS in_use \
         FROM niche_assets a WHERE {filter} ORDER BY a.id"
    )
}

impl Studio {
    /// The assets of `niche`, in the order they were uploaded.
    pub async fn niche_assets(&self, niche: NicheId) -> Result<Vec<NicheAsset>, Error> {
        let rows = sqlx::query(&select_assets("a.niche_id = $1"))
            .bind(niche.get())
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(asset_from_row).collect()
    }

    /// Adds an asset to `niche`'s library. The type is found from the
    /// file's bytes (PNG, JPG, SVG or GLB), at most
    /// [`MAX_NICHE_ASSET_BYTES`], and the description is required.
    pub async fn upload_niche_asset(
        &self,
        niche: NicheId,
        upload: NicheAssetUpload,
    ) -> Result<NicheAsset, NicheAssetError> {
        if upload.bytes.len() > MAX_NICHE_ASSET_BYTES {
            return Err(NicheAssetError::TooLarge);
        }
        let format = Format::sniff(&upload.bytes).ok_or(NicheAssetError::Unsupported)?;
        let description = upload.description.trim();
        if description.is_empty() {
            return Err(NicheAssetError::DescriptionMissing);
        }
        if description.chars().count() > MAX_ASSET_DESCRIPTION_CHARS {
            return Err(NicheAssetError::DescriptionTooLong);
        }
        let stem = safe_stem(&upload.file_name);
        let kind = kind_of(format, &stem);
        let mut tx = self.pool.begin().await?;
        let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM niches WHERE id = $1")
            .bind(niche.get())
            .fetch_optional(&mut *tx)
            .await?;
        if exists.is_none() {
            return Err(NicheAssetError::NicheNotFound);
        }
        // Names are unique within the Niche; the second `logo.png` is
        // `logo-2.png`.
        let taken: Vec<String> =
            sqlx::query_scalar("SELECT name FROM niche_assets WHERE niche_id = $1")
                .bind(niche.get())
                .fetch_all(&mut *tx)
                .await?;
        let extension = format.extension();
        let name = std::iter::once(format!("{stem}.{extension}"))
            .chain((2..).map(|n| format!("{stem}-{n}.{extension}")))
            .find(|name| !taken.contains(name))
            .expect("an unbounded sequence");
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO niche_assets (niche_id, name, kind, description, size_bytes, file) \
             VALUES ($1, $2, $3, $4, $5, '') RETURNING id",
        )
        .bind(niche.get())
        .bind(&name)
        .bind(kind.code())
        .bind(description)
        .bind(upload.bytes.len() as i64)
        .fetch_one(&mut *tx)
        .await?;
        let file = format!("niche-asset-{id}.{extension}");
        self.assets
            .write_niche(niche, &file, &upload.bytes)
            .await
            .map_err(|error| Error::Internal(format!("file error: {error}")))?;
        sqlx::query("UPDATE niche_assets SET file = $2 WHERE id = $1")
            .bind(id)
            .bind(&file)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        tracing::info!(niche = niche.get(), asset = id, %name, "Niche asset uploaded");
        let row = sqlx::query(&select_assets("a.id = $1"))
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        Ok(asset_from_row(&row)?)
    }

    /// Deletes an asset, with its file. While a Production that has not
    /// finished has a Scene that names it, nothing is deleted unless
    /// `confirmed`: the answer lists those Productions so the Operator can
    /// decide. A finished Production keeps its Final Video; it does not
    /// hold the asset.
    pub async fn delete_niche_asset(
        &self,
        id: NicheAssetId,
        confirmed: bool,
    ) -> Result<AssetDeletion, NicheAssetError> {
        let row = sqlx::query("SELECT niche_id, file FROM niche_assets WHERE id = $1")
            .bind(id.get())
            .fetch_optional(&self.pool)
            .await?
            .ok_or(NicheAssetError::NotFound)?;
        let niche = NicheId::from(row.try_get::<i64, _>("niche_id")?);
        let file: String = row.try_get("file")?;
        let users: Vec<i64> = sqlx::query_scalar(&format!(
            "SELECT DISTINCT p.id FROM scene_niche_assets sa \
             JOIN scenes s ON s.id = sa.scene_id \
             JOIN productions p ON p.id = s.production_id \
             WHERE sa.asset_id = $1 AND p.status IN {UNFINISHED} ORDER BY p.id"
        ))
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;
        if !users.is_empty() && !confirmed {
            return Ok(AssetDeletion::InUse {
                productions: users.into_iter().map(ProductionId::from).collect(),
            });
        }
        sqlx::query("DELETE FROM niche_assets WHERE id = $1")
            .bind(id.get())
            .execute(&self.pool)
            .await?;
        let _ = tokio::fs::remove_file(self.assets.niche_path(niche, &file)).await;
        tracing::info!(niche = niche.get(), asset = id.get(), "Niche asset deleted");
        Ok(AssetDeletion::Deleted)
    }

    /// The stored file of an asset.
    pub async fn niche_asset_file(&self, id: NicheAssetId) -> Result<Option<PathBuf>, Error> {
        let row = sqlx::query("SELECT niche_id, file FROM niche_assets WHERE id = $1")
            .bind(id.get())
            .fetch_optional(&self.pool)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let niche = NicheId::from(row.try_get::<i64, _>("niche_id")?);
        let file: String = row.try_get("file")?;
        Ok(Some(self.assets.niche_path(niche, &file)))
    }

    /// The assets of `niche` as Claude is told about them: name, kind and
    /// description. `.glb` models are left out until a Scene can load one
    /// (no GLTFLoader in `vendor/`, and the preview CSP blocks its fetch), so
    /// Claude never writes a Scene that cannot render.
    pub(crate) async fn brief_assets(&self, niche: NicheId) -> Result<Vec<BriefAsset>, Error> {
        Ok(self
            .niche_assets(niche)
            .await?
            .into_iter()
            .filter(|asset| asset.kind != NicheAssetKind::Model)
            .map(|asset| BriefAsset {
                name: asset.name,
                kind: asset.kind.code().to_owned(),
                description: asset.description,
            })
            .collect())
    }

    /// Records which of the Niche's assets the Scene's code names, replacing
    /// what was recorded for its earlier code.
    pub(crate) async fn record_scene_assets(
        &self,
        conn: &mut sqlx::PgConnection,
        scene: SceneId,
        niche: NicheId,
        html: &str,
    ) -> Result<(), Error> {
        let known: Vec<(i64, String)> =
            sqlx::query_as("SELECT id, name FROM niche_assets WHERE niche_id = $1")
                .bind(niche.get())
                .fetch_all(&mut *conn)
                .await?;
        let names: Vec<String> = known.iter().map(|(_, name)| name.clone()).collect();
        let used = names_in(html, &names);
        sqlx::query("DELETE FROM scene_niche_assets WHERE scene_id = $1")
            .bind(scene.get())
            .execute(&mut *conn)
            .await?;
        for (id, _) in known
            .iter()
            .filter(|(_, name)| used.contains(&name.as_str()))
        {
            sqlx::query("INSERT INTO scene_niche_assets (scene_id, asset_id) VALUES ($1, $2)")
                .bind(scene.get())
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
        Ok(())
    }

    /// The assets the Scene's code names, for the renderer.
    pub(crate) async fn scene_render_assets(
        &self,
        scene: SceneId,
    ) -> Result<Vec<SceneAsset>, Error> {
        Ok(self
            .scene_assets(scene)
            .await?
            .into_iter()
            .map(|(name, path)| SceneAsset::new(name, path))
            .collect())
    }

    /// `(name, file)` of every asset the Scene's code names.
    pub(crate) async fn scene_assets(
        &self,
        scene: SceneId,
    ) -> Result<Vec<(String, PathBuf)>, Error> {
        let rows = sqlx::query(
            "SELECT a.niche_id, a.name, a.file FROM scene_niche_assets sa \
             JOIN niche_assets a ON a.id = sa.asset_id WHERE sa.scene_id = $1 ORDER BY a.id",
        )
        .bind(scene.get())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                let niche = NicheId::from(row.try_get::<i64, _>("niche_id")?);
                let file: String = row.try_get("file")?;
                Ok((row.try_get("name")?, self.assets.niche_path(niche, &file)))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_names_an_asset_by_its_exact_file_name() {
        let names = vec![
            "logo.png".to_owned(),
            "logo.png.bak".to_owned(),
            "a.png".to_owned(),
        ];
        let html = r#"<img src="./assets/logo.png"> <img src='assets/b.png'>"#;
        assert_eq!(names_in(html, &names), ["logo.png"]);
        assert_eq!(names_in("loadAsync('./assets/a.png')", &names), ["a.png"]);
        assert!(names_in("assets/ba.png xassets/a.png", &names).is_empty());
    }

    #[test]
    fn names_are_made_safe() {
        assert_eq!(safe_stem("Logo Kanal (1).PNG"), "Logo-Kanal-1");
        assert_eq!(safe_stem("C:\\fotos\\a b.jpg"), "a-b");
        assert_eq!(safe_stem("../../etc/passwd"), "passwd");
        assert_eq!(safe_stem("!!!.png"), "aset");
    }
}
