//! The Coded Scenes gate's signed Scene routes (spec #75, ticket #81): a
//! Coded Scene plays from a URL whose token signs the Production, the Scene
//! and an expiry, so the sandboxed frame needs no cookie. Needs a real
//! Chromium (`CHROME_BIN`): the Dry Run renders its previews, and the last
//! check scrubs a Scene in a sandboxed iframe.

mod common;

use std::process::Command;
use std::time::Duration;

use app::Config;
use common::start_serve_with;
use db::testing::TestDb;
use studio::{
    AssetStore, MasterKey, NicheSettings, NicheStyle, ProductionId, ProductionStatus, SceneId,
    StartProduction, Step, Studio, VisualSource,
};
use time::OffsetDateTime;

/// The policy of every Scene response, as the ticket words it.
const CSP: &str = "sandbox allow-scripts; default-src 'self'; script-src 'self' 'unsafe-inline'; \
                   style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
                   font-src 'self'; connect-src 'none'";

const MASTER_KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

struct AtGate {
    app: app::Running,
    studio: Studio,
    production: ProductionId,
    scenes: Vec<SceneId>,
    _db: TestDb,
    _data: DataDir,
}

struct DataDir(std::path::PathBuf);

impl Drop for DataDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The app (`serve`) and a Studio on the same database, files and master
/// key, with a coded Dry Run waiting at the Coded Scenes gate.
async fn at_the_gate() -> AtGate {
    let test_db = TestDb::create().await;
    let mut config = Config::for_tests(&test_db.url);
    config.master_key = MasterKey::from_hex(MASTER_KEY).unwrap();
    let data = DataDir(config.data_dir.clone());
    let app = start_serve_with(config).await;
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(data.0.clone()))
        .with_master_key(MasterKey::from_hex(MASTER_KEY).unwrap());
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    let production = studio
        .start_production(StartProduction {
            niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    loop {
        studio.work_until_idle().await.unwrap();
        let now = studio.production(production).await.unwrap().unwrap();
        match (now.status, now.step) {
            (ProductionStatus::Waiting, Step::Idea) => {
                let gate = studio.idea_gate(production).await.unwrap().unwrap();
                studio
                    .choose_idea(production, gate.ideas[0].id)
                    .await
                    .unwrap();
            }
            (ProductionStatus::Waiting, Step::Story) => {
                studio.approve_story(production).await.unwrap();
            }
            (ProductionStatus::Waiting, Step::Storyboard) => {
                studio.approve_storyboard(production).await.unwrap();
            }
            (ProductionStatus::Waiting, Step::Visuals) => break,
            other => panic!("the Production went somewhere unexpected: {other:?}"),
        }
    }
    let scenes = studio
        .coded_scenes_gate(production)
        .await
        .unwrap()
        .unwrap()
        .scenes
        .iter()
        .map(|scene| scene.id)
        .collect();
    AtGate {
        app,
        studio,
        production,
        scenes,
        _db: test_db,
        _data: data,
    }
}

async fn fetch(app: &app::Running, path: &str) -> (u16, reqwest::header::HeaderMap, String) {
    let addr = app.http_addr().expect("serves HTTP");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let response = client
        .get(format!("http://{addr}{path}"))
        .send()
        .await
        .expect("request succeeds");
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    (status, headers, response.text().await.unwrap_or_default())
}

fn header<'a>(headers: &'a reqwest::header::HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .unwrap_or_else(|| panic!("no {name} header in {headers:?}"))
        .to_str()
        .unwrap()
}

/// `/coded/<production>/<scene>/<token>/<file>`
fn path(production: ProductionId, scene: SceneId, token: &str, file: &str) -> String {
    format!("/coded/{}/{}/{token}/{file}", production.get(), scene.get())
}

#[tokio::test]
async fn signed_scene_urls_work_without_a_cookie_and_are_sandboxed() {
    let gate = at_the_gate().await;
    let (production, scene) = (gate.production, gate.scenes[0]);
    let studio = &gate.studio;
    let app = &gate.app;
    let in_an_hour = OffsetDateTime::now_utc() + Duration::from_secs(3600);
    let token = studio.scene_preview_token(production, scene, in_an_hour);

    // No session exists in this test at all; the signed path needs none.
    let (status, headers, html) = fetch(app, &path(production, scene, &token, "scene.html")).await;
    assert_eq!(status, 200, "{html}");
    assert!(header(&headers, "content-type").starts_with("text/html"));
    assert_eq!(header(&headers, "content-security-policy"), CSP);
    assert!(html.contains("window.DURATION"), "it is the Coded Scene");
    // The frame is moved by the parent: a bridge answers `seek` messages.
    assert!(html.contains("addEventListener('message'"), "{html}");
    // Its imports reach the app's public bundle, not paths under the token.
    assert!(html.contains("/vendor/three.module.min.js"), "{html}");
    assert!(html.contains("/kit/kit.js"), "{html}");
    assert!(
        html.contains("./style.js"),
        "the style module sits beside it"
    );

    let (status, headers, module) = fetch(app, &path(production, scene, &token, "style.js")).await;
    assert_eq!(status, 200);
    assert_eq!(header(&headers, "content-type"), "text/javascript");
    assert_eq!(header(&headers, "content-security-policy"), CSP);
    assert_eq!(
        header(&headers, "access-control-allow-origin"),
        "*",
        "the opaque-origin frame imports it"
    );
    assert!(module.contains("look"), "{module}");

    // A path from the gate page itself is signed the same way.
    let signed = studio.scene_preview_path(production, scene);
    let (status, _, _) = fetch(app, &signed).await;
    assert_eq!(status, 200, "{signed}");

    // Refused: tampered, expired, for another Scene or Production, malformed.
    let flipped = {
        let mut bytes = token.clone().into_bytes();
        let last = bytes.len() - 1;
        bytes[last] = if bytes[last] == b'0' { b'1' } else { b'0' };
        String::from_utf8(bytes).unwrap()
    };
    let expired = studio.scene_preview_token(
        production,
        scene,
        OffsetDateTime::now_utc() - Duration::from_secs(1),
    );
    let (expiry, signature) = token.split_once('.').unwrap();
    let extended = format!("{}.{signature}", expiry.parse::<i64>().unwrap() + 86_400);
    let other_scene = gate.scenes[1];
    for (what, url) in [
        (
            "tampered signature",
            path(production, scene, &flipped, "scene.html"),
        ),
        ("expired", path(production, scene, &expired, "scene.html")),
        (
            "extended expiry",
            path(production, scene, &extended, "scene.html"),
        ),
        (
            "another Scene",
            path(production, other_scene, &token, "scene.html"),
        ),
        (
            "another Production",
            path(
                ProductionId::from(production.get() + 1),
                scene,
                &token,
                "scene.html",
            ),
        ),
        (
            "not a token",
            path(production, scene, "garbage", "scene.html"),
        ),
        (
            "style module, tampered",
            path(production, scene, &flipped, "style.js"),
        ),
    ] {
        let (status, _, body) = fetch(app, &url).await;
        assert_eq!(status, 403, "{what}: {url} {body}");
    }

    // Unsigned: there is no such route.
    for url in [
        format!("/coded/{}/{}/scene.html", production.get(), scene.get()),
        format!("/coded/{}/{}", production.get(), scene.get()),
        format!("/coded/{}/scene.html", production.get()),
    ] {
        let (status, _, _) = fetch(app, &url).await;
        assert!(status == 404 || status == 403, "{url}: {status}");
    }

    // A signed path names only the Scene and its style module.
    for file in ["other.html", "../scene.html", "assets/logo.png"] {
        let (status, _, _) = fetch(app, &path(production, scene, &token, file)).await;
        assert_eq!(status, 404, "{file}");
    }
    scrubbing_shows_the_frame_at_that_time(&gate).await;
    gate.app.shutdown().await;
}

/// What the gate page does, minus the page: a parent in another origin
/// hosts the Scene in `<iframe sandbox="allow-scripts">` (no
/// `allow-same-origin`), loads it from its signed URL, and posts `seek`.
/// `chrome-headless-shell` takes a screenshot of the parent.
async fn screenshot_at(gate: &AtGate, scene: SceneId, t: f64, out: &std::path::Path) -> Vec<u8> {
    let addr = gate.app.http_addr().expect("serves HTTP");
    let src = format!(
        "http://{addr}{}",
        gate.studio.scene_preview_path(gate.production, scene)
    );
    let host = out.with_extension("html");
    std::fs::write(
        &host,
        format!(
            "<!doctype html><body style=\"margin:0;background:#fff\">\
             <iframe id=\"f\" sandbox=\"allow-scripts\" src=\"{src}\" width=\"270\" height=\"480\" \
             style=\"border:0;display:block\"></iframe><script>\
             document.getElementById('f').addEventListener('load', function () {{ \
             this.contentWindow.postMessage({{ type: 'seek', t: {t} }}, '*'); }});</script>"
        ),
    )
    .unwrap();
    let chrome = std::env::var("CHROME_BIN").expect("CHROME_BIN names chrome-headless-shell");
    let profile = out.with_extension("profile");
    let mut command = Command::new(chrome);
    command
        .args([
            "--no-sandbox",
            "--disable-dev-shm-usage",
            "--use-gl=angle",
            "--use-angle=swiftshader",
            "--enable-unsafe-swiftshader",
            "--ignore-gpu-blocklist",
            "--hide-scrollbars",
            "--force-device-scale-factor=1",
            "--window-size=270,480",
            "--virtual-time-budget=6000",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--screenshot={}", out.display()))
        .arg(format!("file://{}", host.display()));
    // The app answers the frame's requests on this runtime: do not block it.
    let status = tokio::task::spawn_blocking(move || command.output())
        .await
        .unwrap()
        .expect("chrome runs");
    assert!(status.status.success(), "{status:?}");
    let _ = std::fs::remove_dir_all(&profile);
    std::fs::read(out).expect("a screenshot")
}

async fn scrubbing_shows_the_frame_at_that_time(gate: &AtGate) {
    let scene = gate.scenes[0];
    let seconds = gate
        .studio
        .coded_scenes_gate(gate.production)
        .await
        .unwrap()
        .unwrap()
        .scenes[0]
        .duration
        .as_secs_f64();
    let dir = std::env::temp_dir().join(format!("scene-scrub-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let (early, late) = (0.1, seconds * 0.8);
    let first = screenshot_at(gate, scene, early, &dir.join("early.png")).await;
    let again = screenshot_at(gate, scene, early, &dir.join("early-again.png")).await;
    let later = screenshot_at(gate, scene, late, &dir.join("late.png")).await;
    let _ = std::fs::remove_dir_all(&dir);

    assert!(first.len() > 2_000, "the first frame is drawn");
    assert!(later.len() > 2_000, "the later frame is drawn");
    assert_eq!(first, again, "the same time shows the same frame");
    assert_ne!(first, later, "scrubbing to {late:.1}s shows another frame");
}
