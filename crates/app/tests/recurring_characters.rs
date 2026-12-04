//! Smoke tests: the Niche Editor's *Characters* tab (S3-01 `dTwU8`) renders
//! what Studio holds, saving reaches Studio, and Character References are
//! uploaded and served. Behaviour is tested at the Studio seam.

mod common;

use app::Config;
use common::{request, request_json, signed_in_cookie, start_serve_with};
use db::testing::TestDb;
use serde_json::json;
use studio::{AssetStore, CharacterSettings, CharacterVoice, NicheId, NicheSettings, Studio};

struct Tab {
    app: app::Running,
    studio: Studio,
    niche: NicheId,
    session: String,
    _files: DataDir,
    _db: TestDb,
}

/// The app's data directory, removed on drop.
struct DataDir(std::path::PathBuf);

impl Drop for DataDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The app (`serve` only) and a Studio sharing its database and files.
async fn tab() -> Tab {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let data_dir = config.data_dir.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(data_dir.clone()));
    let niche = studio
        .create_niche(NicheSettings {
            name: "Horor Urban Legend".into(),
            content_direction: "Kisah horor dan urban legend Indonesia.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap();
    Tab {
        app,
        studio,
        niche,
        session,
        _files: DataDir(data_dir),
        _db: test_db,
    }
}

fn mbah_sarmi() -> CharacterSettings {
    CharacterSettings {
        name: "Mbah Sarmi".into(),
        look: "Nenek Jawa 70-an, kebaya cokelat pudar.".into(),
        role: "Membuka setiap cerita dengan bisikan.".into(),
        voice: Some(CharacterVoice {
            id: "voice-ratna".into(),
            name: "Ratna".into(),
        }),
    }
}

fn characters_path(niche: NicheId) -> String {
    format!("/niche/{}/characters", niche.get())
}

#[tokio::test]
async fn the_characters_tab_shows_the_niches_recurring_characters() {
    let t = tab().await;
    t.studio
        .create_recurring_character(t.niche, mbah_sarmi())
        .await
        .unwrap();

    let reply = request(
        &t.app,
        "GET",
        &characters_path(t.niche),
        Some(&t.session),
        &[],
    )
    .await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="dTwU8""#), "{html}");
    assert!(html.contains(r#"data-pencil-id="g4HP7C""#));
    assert!(html.contains("Mbah Sarmi"));
    assert!(html.contains("Suara: Ratna"));
    assert!(html.contains("Muncul di 0 dari 0 video Niche ini"));
    assert!(html.contains("Membuat Character Reference"));
    assert!(html.contains("Tambah Recurring Character"));
    // The tab is reachable from the other Niche Editor tabs.
    let general = request(
        &t.app,
        "GET",
        &format!("/niche/{}", t.niche.get()),
        Some(&t.session),
        &[],
    )
    .await;
    assert!(
        general
            .body
            .contains(&format!(r#"href="{}""#, characters_path(t.niche)))
    );
    t.app.shutdown().await;
}

#[tokio::test]
async fn saving_a_recurring_character_reaches_studio() {
    let t = tab().await;
    let form = json!({
        "name": "Pak Darto",
        "look": "Sopir bus malam, 50-an.",
        "role": "",
        "voice": { "id": "voice-budi", "name": "Budi" },
    });

    let reply = request_json(
        &t.app,
        "/api/niche/characters/save",
        &t.session,
        &json!({ "niche": t.niche.get(), "character": null, "form": form }),
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.contains("Saved"), "{}", reply.body);
    let characters = t.studio.recurring_characters(t.niche).await.unwrap();
    assert_eq!(characters.len(), 1);
    assert_eq!(characters[0].name, "Pak Darto");

    let blank = request_json(
        &t.app,
        "/api/niche/characters/save",
        &t.session,
        &json!({ "niche": t.niche.get(), "character": null,
                 "form": { "name": "", "look": "", "role": "", "voice": null } }),
    )
    .await;
    assert!(blank.body.contains("NameMissing"), "{}", blank.body);
    t.app.shutdown().await;
}

/// A tiny PNG: signature and IHDR chunk.
fn png() -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(&[0, 0, 0, 13]);
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    bytes.extend_from_slice(&[0x90, 0x77, 0x53, 0xDE]);
    bytes
}

/// POSTs `file` as the multipart field `file` to `path`.
async fn upload(t: &Tab, path: &str, file: &[u8]) -> reqwest::Response {
    let mut body = b"--XyZ\r\nContent-Disposition: form-data; name=\"file\"; \
        filename=\"sarmi.png\"\r\nContent-Type: image/png\r\n\r\n"
        .to_vec();
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n--XyZ--\r\n");
    let addr = t.app.http_addr().unwrap();
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
        .post(format!("http://{addr}{path}"))
        .header("cookie", &t.session)
        .header("content-type", "multipart/form-data; boundary=XyZ")
        .body(body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn an_uploaded_character_reference_is_stored_and_served() {
    let t = tab().await;
    let id = t
        .studio
        .create_recurring_character(t.niche, mbah_sarmi())
        .await
        .unwrap();
    // No image model is set up here, so generating fails and the upload
    // is allowed.
    t.studio.work_until_idle().await.unwrap();
    let path = format!("/media/characters/{}/reference", id.get());

    let reply = upload(&t, &path, &png()).await;

    assert_eq!(reply.status(), 303);
    assert_eq!(
        reply.headers()["location"],
        format!(
            "{}?character={}&upload=ok",
            characters_path(t.niche),
            id.get()
        )
        .as_str()
    );
    let served = request(&t.app, "GET", &path, Some(&t.session), &[]).await;
    assert_eq!(served.status, 200);
    let addr = t.app.http_addr().unwrap();
    let bytes = reqwest::Client::new()
        .get(format!("http://{addr}{path}"))
        .header("cookie", &t.session)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(bytes.as_ref(), png().as_slice());

    let refused = upload(&t, &path, b"not an image").await;
    assert_eq!(refused.status(), 303);
    assert!(
        refused.headers()["location"]
            .to_str()
            .unwrap()
            .ends_with("upload=unsupported")
    );
    // Behind login.
    let anonymous = request(&t.app, "GET", &path, None, &[]).await;
    assert_eq!(anonymous.status, 303);
    t.app.shutdown().await;
}
