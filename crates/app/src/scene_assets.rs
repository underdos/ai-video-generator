//! Public assets of Coded Scenes (spec #75, #77): the vendor bundle (Three.js,
//! GSAP, fonts), the Scene Kit and the Look sample.
//!
//! None of it needs a session: the bytes are the same ones built into every
//! install, and the Look sample takes only a style, never data. A Scene in the
//! Operator's browser runs in a sandboxed iframe without `allow-same-origin`,
//! so its origin is opaque and its module scripts and fonts are cross-origin
//! requests: every response here allows any origin to read it.
//!
//! Caching: a URL with `?v=<BUNDLE_VERSION>` is immutable for a year (the
//! version changes when the bytes do). Without it the browser revalidates
//! with the version as the `ETag`.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{FromRef, Path, Query, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_ORIGIN, CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG,
    IF_NONE_MATCH, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use renderer::kit;
use renderer::look::{BackgroundStyle, CameraEnergy, CodedLook, Font, presets, style_module};
use renderer::templates::{CameraMove, KitPart, SceneFill, Template, scene_html_with_style};
use renderer::vendor::{self, BUNDLE_VERSION};
use serde::Deserialize;
use studio::{ProductionId, SceneId, ScenePreviewRefusal, Studio};

/// The response policy of every page that runs a Scene (ADR-0009, Isolation):
/// a sandbox without `allow-same-origin`, and nothing but the app's own files.
pub const SCENE_CSP: &str = "sandbox allow-scripts; default-src 'self'; \
    script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob:; font-src 'self'; connect-src 'none'";

const VENDOR_PREFIX: &str = "/vendor/";
const KIT_PREFIX: &str = "/kit/";
const SAMPLE_PATH: &str = "/look-sample";
const SAMPLE_STYLE_PATH: &str = "/look-sample/style.js";
/// The Coded Scenes gate's signed Scene routes: `/coded/<production>/<scene>/<token>/<file>`.
const CODED_PREFIX: &str = "/coded/";

/// Whether `path` is one of these routes (reachable without a session).
pub fn is_public(path: &str) -> bool {
    path.starts_with(VENDOR_PREFIX)
        || path.starts_with(KIT_PREFIX)
        || path == SAMPLE_PATH
        || path == SAMPLE_STYLE_PATH
        // The token in the path is the credential.
        || path.starts_with(CODED_PREFIX)
}

pub fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    Studio: FromRef<S>,
{
    Router::new()
        .route(
            "/coded/{production}/{scene}/{token}/{*file}",
            get(coded_scene_file),
        )
        .route("/vendor/{*path}", get(vendor_file))
        .route("/kit/{*path}", get(kit_file))
        .route(SAMPLE_PATH, get(look_sample))
        .route(SAMPLE_STYLE_PATH, get(look_sample_style))
}

#[derive(Deserialize)]
struct VersionQuery {
    v: Option<String>,
}

async fn vendor_file(
    Path(path): Path<String>,
    Query(query): Query<VersionQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(asset) = vendor::get(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let versioned = query.v.as_deref() == Some(BUNDLE_VERSION);
    let body = if path == "fonts.css" && versioned {
        // The fonts are the stylesheet's own relative URLs: version them too.
        let css = String::from_utf8_lossy(asset.bytes)
            .replace(".woff2\"", &format!(".woff2?v={BUNDLE_VERSION}\""));
        Bytes::from(css)
    } else {
        Bytes::from_static(asset.bytes)
    };
    asset_response(asset.content_type, body, versioned, &headers)
}

async fn kit_file(
    Path(path): Path<String>,
    Query(query): Query<VersionQuery>,
    headers: HeaderMap,
) -> Response {
    match kit::get(&path) {
        Some(asset) => asset_response(
            asset.content_type,
            Bytes::from_static(asset.bytes),
            query.v.as_deref() == Some(BUNDLE_VERSION),
            &headers,
        ),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn asset_response(
    content_type: &'static str,
    body: Bytes,
    versioned: bool,
    request: &HeaderMap,
) -> Response {
    let (etag, cache) = if versioned {
        (
            format!("\"v{BUNDLE_VERSION}-pinned\""),
            "public, max-age=31536000, immutable",
        )
    } else {
        (format!("\"v{BUNDLE_VERSION}\""), "public, no-cache")
    };
    let mut response = if request
        .get(IF_NONE_MATCH)
        .is_some_and(|sent| sent.as_bytes() == etag.as_bytes())
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        (
            [(CONTENT_TYPE, HeaderValue::from_static(content_type))],
            body,
        )
            .into_response()
    };
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    if let Ok(etag) = HeaderValue::from_str(&etag) {
        headers.insert(ETAG, etag);
    }
    response
}

/// The Look in the query of the sample: every part is optional and falls back
/// to the first preset.
#[derive(Deserialize)]
struct LookQuery {
    background: Option<String>,
    primary: Option<String>,
    accent: Option<String>,
    text: Option<String>,
    font: Option<Font>,
    style: Option<BackgroundStyle>,
    energy: Option<CameraEnergy>,
}

impl LookQuery {
    fn look(self) -> Result<CodedLook, (StatusCode, String)> {
        let mut look = presets().remove(0).look;
        if let Some(v) = self.background {
            look.palette.background = v;
        }
        if let Some(v) = self.primary {
            look.palette.primary = v;
        }
        if let Some(v) = self.accent {
            look.palette.accent = v;
        }
        if let Some(v) = self.text {
            look.palette.text = v;
        }
        look.font = self.font.unwrap_or(look.font);
        look.background = self.style.unwrap_or(look.background);
        look.energy = self.energy.unwrap_or(look.energy);
        look.validate()
            .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()))?;
        Ok(look)
    }
}

/// `GET /look-sample?...`: a short kit template in the Coded Look of the
/// query, looping, for the Niche editor's live sample. Sandboxed like a Scene.
async fn look_sample(Query(query): Query<LookQuery>) -> Response {
    let look = match query.look() {
        Ok(look) => look,
        Err(refusal) => return refusal.into_response(),
    };
    let fill = SceneFill {
        blocks: vec![
            "Judul contoh".into(),
            "Kata kunci".into(),
            "Gerak kamera".into(),
        ],
        camera: match look.energy {
            CameraEnergy::Tenang => CameraMove::Drift,
            CameraEnergy::Sedang => CameraMove::Orbit,
            CameraEnergy::Dinamis => CameraMove::Push,
        },
        parts: vec![KitPart::Shapes, KitPart::Particles],
        duration: 6.0,
        character: None,
    };
    let style_url = format!("{SAMPLE_STYLE_PATH}?{}", canonical_query(&look));
    let html = scene_html_with_style(Template::Keywords, &fill, &look, &style_url);
    let html = versioned_public_urls(html);
    // A Scene is moved by seek(t) alone; this page plays it on a loop.
    let html = html.replace(
        "</body>",
        "<script>(function loop(){ if (window.seek) window.seek((performance.now() / 1000) % window.DURATION); requestAnimationFrame(loop); })();</script></body>",
    );
    sandboxed(([(CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response())
}

/// Points a Scene's relative `./vendor/..` and `./kit/..` imports at the
/// app's public files, at versioned (immutable) URLs: the Scene sits under a
/// path of its own, and the renderer's offline mapping does not exist here.
fn versioned_public_urls(mut html: String) -> String {
    let versioned = |url: &str| {
        let (dir, file) = url.rsplit_once('/').expect("a path");
        format!(
            "/{}/{file}?v={BUNDLE_VERSION}",
            dir.trim_start_matches("./")
        )
    };
    for url in [
        "./vendor/fonts.css",
        "./vendor/three.module.min.js",
        "./vendor/gsap.min.js",
        "./kit/kit.js",
    ] {
        html = html.replace(url, &versioned(url));
    }
    html
}

/// The frame's half of the live preview: the parent page sends
/// `{type: 'seek', t}` and the Scene shows that moment through its own
/// `seek`. A Scene is moved by `seek(t)` alone (ADR-0009), so scrubbing and
/// playing are the same call. It shows the first frame once loaded.
const PREVIEW_BRIDGE: &str = "<script>(function () { var pending = 0; \
function show(t) { pending = t; if (typeof window.seek === 'function') window.seek(t); } \
window.addEventListener('message', function (e) { var d = e.data; \
if (d && d.type === 'seek' && typeof d.t === 'number') show(d.t); }); \
window.addEventListener('load', function () { show(pending); }); })();</script>";

/// `GET /coded/<production>/<scene>/<token>/<file>`: the Coded Scene
/// (`scene.html`) or its style module (`style.js`) for the Coded Scenes
/// gate. The token signs the Production, the Scene and an expiry, so no
/// cookie is needed; a bad or expired one is 403. Every response carries the
/// Scene policy ([`SCENE_CSP`]).
async fn coded_scene_file(
    State(studio): State<Studio>,
    Path((production, scene, token, file)): Path<(i64, i64, String, String)>,
) -> Response {
    let found = studio
        .scene_preview_file(
            ProductionId::from(production),
            SceneId::from(scene),
            &token,
            &file,
        )
        .await;
    let found = match found {
        Ok(found) => found,
        Err(ScenePreviewRefusal::Forbidden) => {
            return sandboxed(StatusCode::FORBIDDEN.into_response());
        }
        Err(ScenePreviewRefusal::NotFound) => {
            return sandboxed(StatusCode::NOT_FOUND.into_response());
        }
    };
    let bytes = match tokio::fs::read(&found.path).await {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::error!(%error, "could not read a Coded Scene file");
            return sandboxed(StatusCode::NOT_FOUND.into_response());
        }
    };
    let body = if file == "scene.html" {
        let html = versioned_public_urls(String::from_utf8_lossy(&bytes).into_owned());
        let html = match html.rfind("</body>") {
            Some(at) => format!("{}{PREVIEW_BRIDGE}{}", &html[..at], &html[at..]),
            None => format!("{html}{PREVIEW_BRIDGE}"),
        };
        Bytes::from(html)
    } else {
        Bytes::from(bytes)
    };
    let mut response = sandboxed(([(CONTENT_TYPE, found.content_type)], body).into_response());
    let headers = response.headers_mut();
    // The token is a credential: keep it out of caches and Referer headers.
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if file != "scene.html" {
        // The sandboxed frame has an opaque origin: its module import is
        // cross-origin.
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    }
    response
}

/// `GET /look-sample/style.js?...`: the style module of the sample's Look.
async fn look_sample_style(Query(query): Query<LookQuery>) -> Response {
    let look = match query.look() {
        Ok(look) => look,
        Err(refusal) => return refusal.into_response(),
    };
    let mut response =
        sandboxed(([(CONTENT_TYPE, "text/javascript")], style_module(&look)).into_response());
    response
        .headers_mut()
        .insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    response
}

fn sandboxed(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(SCENE_CSP));
    response
}

/// `background=%230a1020&...` for a validated Look.
fn canonical_query(look: &CodedLook) -> String {
    let name = |value: serde_json::Value| value.as_str().unwrap_or_default().to_owned();
    let colour = |hex: &str| hex.replace('#', "%23");
    format!(
        "background={}&primary={}&accent={}&text={}&font={}&style={}&energy={}",
        colour(&look.palette.background),
        colour(&look.palette.primary),
        colour(&look.palette.accent),
        colour(&look.palette.text),
        name(serde_json::to_value(look.font).expect("serialises")),
        name(serde_json::to_value(look.background).expect("serialises")),
        name(serde_json::to_value(look.energy).expect("serialises")),
    )
}
