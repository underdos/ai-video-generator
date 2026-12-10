//! Seam 1: the Niche asset library for Coded Scenes (spec #75, ticket #83,
//! US 11-13): uploads of PNG, JPG, SVG and GLB up to 20 MB with a
//! description, and a delete that warns while an unfinished Production
//! uses the asset. (That a Scene gets the assets it names is in
//! `renderer/tests/render.rs` and `coded_claude.rs`.) No Chromium here.

mod common;

use common::{Harness, short_niche, studio};
use studio::{
    AssetDeletion, MAX_NICHE_ASSET_BYTES, NicheAssetError, NicheAssetKind, NicheAssetUpload,
    NicheId, StartProduction,
};

fn png(len: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(len, 0);
    bytes
}

fn jpg() -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
    bytes.resize(640 * 1024, 7);
    bytes
}

fn svg() -> Vec<u8> {
    b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>"
        .to_vec()
}

fn glb() -> Vec<u8> {
    let mut bytes = b"glTF\x02\x00\x00\x00".to_vec();
    bytes.resize(1_800_000, 1);
    bytes
}

fn upload(file_name: &str, description: &str, bytes: Vec<u8>) -> NicheAssetUpload {
    NicheAssetUpload {
        file_name: file_name.into(),
        description: description.into(),
        bytes,
    }
}

fn start(niche: NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: "Penunggu Jembatan Ancol".into(),
        format: None,
        video_budget: None,
        dry_run: true,
        narrator_voice: None,
    }
}

/// A Production of `niche` whose first Scene names `asset`.
async fn production_using(h: &Harness, niche: NicheId, asset: studio::NicheAssetId) -> i64 {
    let production = h.studio.start_production(start(niche)).await.unwrap();
    sqlx::query(
        "INSERT INTO stories (production_id, title, mood, created_at, updated_at) \
         VALUES ($1, 'Judul', 'tenang', now(), now())",
    )
    .bind(production.get())
    .execute(&h.pool)
    .await
    .unwrap();
    let scene: i64 = sqlx::query_scalar(
        "INSERT INTO scenes (production_id, position, visual_description, duration_ms) \
         VALUES ($1, 0, 'x', 1000) RETURNING id",
    )
    .bind(production.get())
    .fetch_one(&h.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO scene_niche_assets (scene_id, asset_id) VALUES ($1, $2)")
        .bind(scene)
        .bind(asset.get())
        .execute(&h.pool)
        .await
        .unwrap();
    production.get()
}

#[tokio::test]
async fn png_jpg_svg_and_glb_are_accepted_with_their_description() {
    let h = studio().await;
    let niche = short_niche(&h.studio).await;
    let files = [
        (
            "logo-kanal.svg",
            "Logo kanal, putih",
            svg(),
            NicheAssetKind::Logo,
        ),
        (
            "tekstur-kertas.jpg",
            "Tekstur kertas tua",
            jpg(),
            NicheAssetKind::Image,
        ),
        (
            "foto.png",
            "Foto jembatan",
            png(2048),
            NicheAssetKind::Image,
        ),
        (
            "burung-hantu.glb",
            "Maskot low-poly",
            glb(),
            NicheAssetKind::Model,
        ),
    ];

    for (name, description, bytes, kind) in &files {
        let size = bytes.len() as u64;
        let asset = h
            .studio
            .upload_niche_asset(niche, upload(name, description, bytes.clone()))
            .await
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(asset.name, *name);
        assert_eq!(asset.kind, *kind);
        assert_eq!(asset.description, *description);
        assert_eq!(asset.size_bytes, size);
        assert!(!asset.in_use);
        let file = h.studio.niche_asset_file(asset.id).await.unwrap().unwrap();
        assert_eq!(std::fs::read(file).unwrap(), *bytes, "{name} is stored");
    }

    let listed = h.studio.niche_assets(niche).await.unwrap();
    let names: Vec<_> = listed.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "logo-kanal.svg",
            "tekstur-kertas.jpg",
            "foto.png",
            "burung-hantu.glb"
        ]
    );
}

#[tokio::test]
async fn twenty_megabytes_fit_and_twenty_one_do_not() {
    let h = studio().await;
    let niche = short_niche(&h.studio).await;
    assert_eq!(MAX_NICHE_ASSET_BYTES, 20 * 1024 * 1024);

    h.studio
        .upload_niche_asset(
            niche,
            upload("pas.png", "Tepat 20 MB", png(MAX_NICHE_ASSET_BYTES)),
        )
        .await
        .expect("20 MB is accepted");
    let error = h
        .studio
        .upload_niche_asset(
            niche,
            upload("besar.png", "Terlalu besar", png(21 * 1024 * 1024)),
        )
        .await
        .unwrap_err();

    assert!(matches!(error, NicheAssetError::TooLarge), "{error:?}");
    assert_eq!(
        error.message(),
        "File terlalu besar: maksimal 20 MB per file."
    );
    assert_eq!(h.studio.niche_assets(niche).await.unwrap().len(), 1);
}

#[tokio::test]
async fn another_type_or_a_missing_description_is_refused_with_a_message() {
    let h = studio().await;
    let niche = short_niche(&h.studio).await;

    let pdf = h
        .studio
        .upload_niche_asset(
            niche,
            upload("brosur.pdf", "Brosur", b"%PDF-1.7 ...".to_vec()),
        )
        .await
        .unwrap_err();
    // The name says png, the bytes say otherwise.
    let fake = h
        .studio
        .upload_niche_asset(
            niche,
            upload("palsu.png", "Palsu", b"bukan gambar".to_vec()),
        )
        .await
        .unwrap_err();
    let blank = h
        .studio
        .upload_niche_asset(niche, upload("logo.png", "   ", png(64)))
        .await
        .unwrap_err();
    let missing = h
        .studio
        .upload_niche_asset(NicheId::from(9_999), upload("a.png", "A", png(64)))
        .await
        .unwrap_err();

    assert!(matches!(pdf, NicheAssetError::Unsupported));
    assert!(matches!(fake, NicheAssetError::Unsupported));
    assert_eq!(
        pdf.message(),
        "Jenis file tidak didukung. Gunakan PNG, JPG, SVG, atau GLB."
    );
    assert!(matches!(blank, NicheAssetError::DescriptionMissing));
    assert_eq!(
        blank.message(),
        "Tulis deskripsi singkat supaya Claude tahu kapan memakainya."
    );
    assert!(matches!(missing, NicheAssetError::NicheNotFound));
    assert!(h.studio.niche_assets(niche).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_name_is_made_safe_and_unique_within_the_niche() {
    let h = studio().await;
    let niche = short_niche(&h.studio).await;

    let first = h
        .studio
        .upload_niche_asset(niche, upload("Logo Kanal (1).PNG", "Logo", png(64)))
        .await
        .unwrap();
    let second = h
        .studio
        .upload_niche_asset(niche, upload("Logo Kanal (1).PNG", "Logo lagi", png(64)))
        .await
        .unwrap();

    assert_eq!(first.name, "Logo-Kanal-1.png");
    assert_eq!(second.name, "Logo-Kanal-1-2.png");
    assert_eq!(first.kind, NicheAssetKind::Logo, "named logo");
}

#[tokio::test]
async fn an_unused_asset_deletes_at_once_with_its_file() {
    let h = studio().await;
    let niche = short_niche(&h.studio).await;
    let asset = h
        .studio
        .upload_niche_asset(niche, upload("logo.png", "Logo", png(64)))
        .await
        .unwrap();
    let file = h.studio.niche_asset_file(asset.id).await.unwrap().unwrap();

    let outcome = h.studio.delete_niche_asset(asset.id, false).await.unwrap();

    assert_eq!(outcome, AssetDeletion::Deleted);
    assert!(h.studio.niche_assets(niche).await.unwrap().is_empty());
    assert!(!file.exists());
}

#[tokio::test]
async fn deleting_an_asset_an_unfinished_production_uses_warns_first() {
    let h = studio().await;
    let niche = short_niche(&h.studio).await;
    let asset = h
        .studio
        .upload_niche_asset(niche, upload("maskot.glb", "Maskot", glb()))
        .await
        .unwrap();
    let production = production_using(&h, niche, asset.id).await;

    let listed = h.studio.niche_assets(niche).await.unwrap();
    assert!(listed[0].in_use, "the list says it is in use");
    let warned = h.studio.delete_niche_asset(asset.id, false).await.unwrap();

    assert_eq!(
        warned,
        AssetDeletion::InUse {
            productions: vec![production.into()]
        }
    );
    assert_eq!(h.studio.niche_assets(niche).await.unwrap().len(), 1, "kept");

    // Confirmed, it goes.
    let outcome = h.studio.delete_niche_asset(asset.id, true).await.unwrap();
    assert_eq!(outcome, AssetDeletion::Deleted);
    assert!(h.studio.niche_assets(niche).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_finished_production_does_not_hold_an_asset() {
    let h = studio().await;
    let niche = short_niche(&h.studio).await;
    let asset = h
        .studio
        .upload_niche_asset(niche, upload("logo.png", "Logo", png(64)))
        .await
        .unwrap();
    let production = production_using(&h, niche, asset.id).await;
    sqlx::query("UPDATE productions SET status = 'done' WHERE id = $1")
        .bind(production)
        .execute(&h.pool)
        .await
        .unwrap();

    assert!(!h.studio.niche_assets(niche).await.unwrap()[0].in_use);
    let outcome = h.studio.delete_niche_asset(asset.id, false).await.unwrap();

    assert_eq!(outcome, AssetDeletion::Deleted);
}
