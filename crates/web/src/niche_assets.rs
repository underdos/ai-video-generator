//! A Niche's asset library from the browser: the server functions behind the
//! Niche Editor's *Aset Niche* card (S9-01 `WYQWo`, spec #75 #83) and the plain
//! data they exchange. Studio decides; this module only translates for the
//! browser. Files are uploaded to [`ASSET_UPLOAD_ROUTE`] (an Axum route in the
//! app), which answers with an [`AssetUploadReply`].

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// `POST` (multipart, fields `file` and `description`) adds an asset to the
/// Niche `id`; the answer is a JSON [`AssetUploadReply`].
pub const ASSET_UPLOAD_ROUTE: &str = "/media/niches/{id}/assets";

/// Where the assets of the Niche `id` are uploaded to.
pub fn asset_upload_path(id: i64) -> String {
    format!("/media/niches/{id}/assets")
}

/// The multipart field of the file.
pub const FILE_FIELD: &str = "file";

/// The multipart field of the description.
pub const DESCRIPTION_FIELD: &str = "description";

/// The largest asset file, as Studio's `MAX_NICHE_ASSET_BYTES` (the app's
/// tests keep the two equal): the browser refuses a larger file before
/// sending it.
pub const MAX_ASSET_BYTES: u64 = 20 * 1024 * 1024;

/// The message for a file over [`MAX_ASSET_BYTES`].
pub const TOO_LARGE_MESSAGE: &str = "File terlalu besar: maksimal 20 MB per file.";

/// How an upload went, for the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetUploadReply {
    pub ok: bool,
    /// What the Operator reads, in Bahasa Indonesia.
    pub message: String,
}

/// An asset in the list (`B4U47g`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetView {
    pub id: i64,
    pub name: String,
    /// `logo`, `image` or `model`.
    pub kind: String,
    pub description: String,
    /// `SVG · 24 KB`.
    pub meta: String,
    /// An unfinished Production uses it.
    pub in_use: bool,
}

/// What *Hapus* did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeleteAssetOutcome {
    Deleted,
    /// Unfinished Productions use the asset and nothing was deleted: ask
    /// the Operator to confirm.
    Confirm {
        productions: u32,
    },
    NotFound,
}

/// `24 KB`, `1,8 MB`: a size as the list shows it.
pub fn format_size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        let tenths = (bytes * 10 + MB / 2) / MB;
        format!("{},{} MB", tenths / 10, tenths % 10)
    } else {
        format!("{} KB", bytes.div_ceil(1024).max(1))
    }
}

/// Uploads `file` with its `description` to the Niche `niche`.
#[cfg(feature = "hydrate")]
pub async fn upload(niche: i64, file: &web_sys::File, description: &str) -> AssetUploadReply {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{FormData, RequestInit, Response};

    let failed = || AssetUploadReply {
        ok: false,
        message: "Aset tidak bisa diunggah. Coba lagi.".to_owned(),
    };
    async fn send(
        niche: i64,
        file: &web_sys::File,
        description: &str,
    ) -> Result<Option<String>, JsValue> {
        let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
        let form = FormData::new()?;
        form.append_with_blob_and_filename(FILE_FIELD, file, &file.name())?;
        form.append_with_str(DESCRIPTION_FIELD, description)?;
        let init = RequestInit::new();
        init.set_method("POST");
        init.set_body(&form);
        let url = asset_upload_path(niche);
        let response: Response = JsFuture::from(window.fetch_with_str_and_init(&url, &init))
            .await?
            .unchecked_into();
        if response.status() == 413 {
            return Ok(None);
        }
        let text = JsFuture::from(response.text()?).await?;
        Ok(Some(text.as_string().unwrap_or_default()))
    }
    match send(niche, file, description).await {
        Ok(None) => AssetUploadReply {
            ok: false,
            message: TOO_LARGE_MESSAGE.to_owned(),
        },
        Ok(Some(text)) => serde_json::from_str(&text).unwrap_or_else(|_| failed()),
        Err(_) => failed(),
    }
}

/// *Aset Niche*: `POST /api/niche/assets/load`.
#[server(endpoint = "niche/assets/load")]
pub async fn load_niche_assets(niche: i64) -> Result<Vec<AssetView>, ServerFnError> {
    let assets = studio()?
        .niche_assets(niche.into())
        .await
        .map_err(internal)?;
    Ok(assets
        .into_iter()
        .map(|asset| AssetView {
            id: asset.id.get(),
            kind: asset.kind.code().to_owned(),
            meta: format!("{} · {}", asset.format, format_size(asset.size_bytes)),
            in_use: asset.in_use,
            name: asset.name,
            description: asset.description,
        })
        .collect())
}

/// *Hapus*: `POST /api/niche/assets/delete`. Without `confirmed`, an asset
/// that an unfinished Production uses is not deleted: the answer is
/// [`DeleteAssetOutcome::Confirm`].
#[server(endpoint = "niche/assets/delete")]
pub async fn delete_niche_asset(
    id: i64,
    confirmed: bool,
) -> Result<DeleteAssetOutcome, ServerFnError> {
    use studio::{AssetDeletion, NicheAssetError};

    match studio()?.delete_niche_asset(id.into(), confirmed).await {
        Ok(AssetDeletion::Deleted) => Ok(DeleteAssetOutcome::Deleted),
        Ok(AssetDeletion::InUse { productions }) => Ok(DeleteAssetOutcome::Confirm {
            productions: u32::try_from(productions.len()).unwrap_or(u32::MAX),
        }),
        Err(NicheAssetError::NotFound) => Ok(DeleteAssetOutcome::NotFound),
        Err(error) => Err(internal(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_the_design() {
        assert_eq!(format_size(24 * 1024), "24 KB");
        assert_eq!(format_size(640 * 1024), "640 KB");
        assert_eq!(format_size(1_800_000), "1,7 MB");
        assert_eq!(format_size(1_887_437), "1,8 MB");
        assert_eq!(format_size(20 * 1024 * 1024), "20,0 MB");
        assert_eq!(format_size(10), "1 KB");
    }
}
