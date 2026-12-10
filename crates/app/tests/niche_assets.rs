//! Smoke tests: the Niche Editor's *Aset Niche* card (S9-01 `WYQWo`, spec
//! #75 #83) shows the library of a coded Niche, uploads reach Studio with
//! the limits and messages of US 12, and a delete warns while an unfinished
//! Production uses the asset (US 13). Behaviour is tested at the Studio seam
//! (`studio/tests/niche_assets.rs`).

mod common;

use app::Config;
use common::{request, signed_in_cookie, start_serve_with};
use db::testing::TestDb;
use studio::{NicheId, NicheSettings, NicheStyle, StartProduction, Studio, VisualSource};
use web::niche_assets::AssetUploadReply;

struct Tab {
    app: app::Running,
    studio: Studio,
    pool: db::PgPool,
    niche: NicheId,
    session: String,
    _files: DataDir,
    _db: TestDb,
}

struct DataDir(std::path::PathBuf);

impl Drop for DataDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn tab(visual_source: VisualSource) -> Tab {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let data_dir = config.data_dir.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let pool = db::connect(&test_db.url).await.expect("connect");
    let studio = Studio::new(pool.clone());
    let niche = studio
        .create_niche(NicheSettings {
            name: "Horor Urban Legend".into(),
            content_direction: "Kisah horor dan urban legend Indonesia.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source,
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    Tab {
        app,
        studio,
        pool,
        niche,
        session,
        _files: DataDir(data_dir),
        _db: test_db,
    }
}

fn png(len: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(len, 0);
    bytes
}

/// POSTs a file and a description to the Niche's upload route.
async fn upload(t: &Tab, file_name: &str, file: &[u8], description: &str) -> AssetUploadReply {
    let mut body = format!(
        "--XyZ\r\nContent-Disposition: form-data; name=\"description\"\r\n\r\n{description}\r\n\
         --XyZ\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n--XyZ--\r\n");
    let addr = t.app.http_addr().unwrap();
    let reply = reqwest::Client::new()
        .post(format!(
            "http://{addr}{}",
            web::niche_assets::asset_upload_path(t.niche.get())
        ))
        .header("cookie", &t.session)
        .header("content-type", "multipart/form-data; boundary=XyZ")
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 200);
    reply.json().await.unwrap()
}

async fn style_page(t: &Tab) -> String {
    let path = format!("/niche/{}/gaya-suara", t.niche.get());
    let reply = request(&t.app, "GET", &path, Some(&t.session), &[]).await;
    assert_eq!(reply.status, 200);
    reply.body
}

#[test]
fn the_browser_and_studio_agree_on_the_size_limit() {
    assert_eq!(
        web::niche_assets::MAX_ASSET_BYTES,
        studio::MAX_NICHE_ASSET_BYTES as u64
    );
}

#[tokio::test]
async fn a_coded_niche_lists_its_assets_with_a_dropzone() {
    let t = tab(VisualSource::Coded).await;

    let reply = upload(&t, "Logo Kanal.png", &png(2048), "Logo kanal, putih").await;
    assert!(reply.ok, "{reply:?}");
    let html = style_page(&t).await;

    assert!(html.contains(r#"data-pencil-id="WYQWo""#), "{html}");
    assert!(html.contains("Aset Niche"));
    assert!(html.contains("Logo-Kanal.png"), "{html}");
    assert!(html.contains("Logo kanal, putih"));
    assert!(html.contains("PNG · 2 KB"));
    assert!(html.contains("Unggah aset"));
    assert!(html.contains("Seret file ke sini · PNG, JPG, SVG, atau GLB · maks. 20 MB per file"));
    assert!(
        !html.contains("Dipakai Produksi berjalan"),
        "no unfinished Production"
    );
    t.app.shutdown().await;
}

#[tokio::test]
async fn a_generated_niche_has_no_asset_card() {
    let t = tab(VisualSource::Generated).await;

    let html = style_page(&t).await;

    assert!(!html.contains(r#"data-pencil-id="WYQWo""#), "{html}");
    t.app.shutdown().await;
}

#[tokio::test]
async fn uploads_over_the_limit_or_of_another_type_are_refused_in_indonesian() {
    let t = tab(VisualSource::Coded).await;

    let big = upload(&t, "besar.png", &png(21 * 1024 * 1024), "Terlalu besar").await;
    let pdf = upload(&t, "brosur.pdf", b"%PDF-1.7", "Brosur").await;
    let blank = upload(&t, "logo.png", &png(64), "").await;
    let fits = upload(&t, "pas.png", &png(20 * 1024 * 1024), "Tepat 20 MB").await;

    assert_eq!(
        big,
        AssetUploadReply {
            ok: false,
            message: "File terlalu besar: maksimal 20 MB per file.".into()
        }
    );
    assert_eq!(
        pdf.message,
        "Jenis file tidak didukung. Gunakan PNG, JPG, SVG, atau GLB."
    );
    assert!(!blank.ok);
    assert!(fits.ok, "{fits:?}");
    assert_eq!(t.studio.niche_assets(t.niche).await.unwrap().len(), 1);
    t.app.shutdown().await;
}

#[tokio::test]
async fn deleting_an_asset_an_unfinished_production_uses_warns_and_an_unused_one_goes_at_once() {
    let t = tab(VisualSource::Coded).await;
    assert!(upload(&t, "logo.png", &png(64), "Logo").await.ok);
    assert!(upload(&t, "latar.png", &png(64), "Latar").await.ok);
    let assets = t.studio.niche_assets(t.niche).await.unwrap();
    let (used, unused) = (&assets[0], &assets[1]);
    let production = t
        .studio
        .start_production(StartProduction {
            niche: t.niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO stories (production_id, title, mood, created_at, updated_at) \
         VALUES ($1, 'Judul', 'tenang', now(), now())",
    )
    .bind(production.get())
    .execute(&t.pool)
    .await
    .unwrap();
    sqlx::query(
        "WITH s AS (INSERT INTO scenes (production_id, position, visual_description, duration_ms) \
         VALUES ($1, 0, 'x', 1000) RETURNING id) \
         INSERT INTO scene_niche_assets (scene_id, asset_id) SELECT id, $2 FROM s",
    )
    .bind(production.get())
    .bind(used.id.get())
    .execute(&t.pool)
    .await
    .unwrap();

    let html = style_page(&t).await;
    assert!(html.contains("Dipakai Produksi berjalan"), "{html}");
    let delete = |id: i64, confirmed: &'static str| {
        let t = &t;
        async move {
            let id = id.to_string();
            request(
                &t.app,
                "POST",
                "/api/niche/assets/delete",
                Some(&t.session),
                &[("id", id.as_str()), ("confirmed", confirmed)],
            )
            .await
        }
    };

    let warned = delete(used.id.get(), "false").await;
    let at_once = delete(unused.id.get(), "false").await;
    assert!(warned.body.contains("Confirm"), "{}", warned.body);
    assert!(warned.body.contains('1'), "one Production: {}", warned.body);
    assert!(at_once.body.contains("Deleted"), "{}", at_once.body);
    assert_eq!(
        t.studio.niche_assets(t.niche).await.unwrap().len(),
        1,
        "kept"
    );
    let confirmed = delete(used.id.get(), "true").await;
    assert!(confirmed.body.contains("Deleted"), "{}", confirmed.body);
    assert!(t.studio.niche_assets(t.niche).await.unwrap().is_empty());
    t.app.shutdown().await;
}
