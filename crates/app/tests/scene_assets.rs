//! The public Scene assets (#77): the vendor bundle, the Scene Kit and the
//! Look sample are reachable without a session, and the sample is sandboxed.

mod common;

use common::start_serve;
use db::testing::TestDb;
use renderer::{kit, vendor};

/// One GET without any cookie: status, headers (lower-case names) and body.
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

#[tokio::test]
async fn the_vendor_bundle_kit_and_fonts_need_no_session() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    // No Operator password exists yet: every other route redirects to setup.
    let (status, _, _) = fetch(&app, "/niches").await;
    assert_eq!(status, 303, "other routes still need a session");

    for (path, content_type) in [
        ("/vendor/three.module.min.js", "text/javascript"),
        ("/vendor/gsap.min.js", "text/javascript"),
        ("/vendor/fonts.css", "text/css"),
        ("/vendor/fonts/inter.woff2", "font/woff2"),
        ("/kit/kit.js", "text/javascript"),
    ] {
        let (status, headers, _) = fetch(&app, path).await;
        assert_eq!(status, 200, "{path}");
        assert_eq!(header(&headers, "content-type"), content_type, "{path}");
        // Module scripts and fonts load from the sandboxed (opaque-origin) frame.
        assert_eq!(
            header(&headers, "access-control-allow-origin"),
            "*",
            "{path}"
        );
    }
    let (_, _, body) = fetch(&app, "/kit/kit.js").await;
    assert_eq!(body, kit::SOURCE);
    app.shutdown().await;
}

#[tokio::test]
async fn assets_are_immutable_for_their_version_and_revalidated_otherwise() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let version = vendor::BUNDLE_VERSION;

    let (_, headers, _) = fetch(&app, &format!("/vendor/gsap.min.js?v={version}")).await;
    let cache = header(&headers, "cache-control");
    assert!(
        cache.contains("immutable") && cache.contains("max-age=31536000"),
        "{cache}"
    );

    // Without the version in the URL the browser must check back.
    let (_, headers, _) = fetch(&app, "/vendor/gsap.min.js").await;
    let cache = header(&headers, "cache-control");
    assert!(
        cache.contains("no-cache") && !cache.contains("immutable"),
        "{cache}"
    );
    assert!(header(&headers, "etag").contains(version));

    // fonts.css points at its fonts with the same version.
    let (_, _, css) = fetch(&app, &format!("/vendor/fonts.css?v={version}")).await;
    assert!(css.contains(&format!("inter.woff2?v={version}")), "{css}");
    app.shutdown().await;
}

#[tokio::test]
async fn an_unknown_or_escaping_asset_path_is_404() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    for path in [
        "/vendor/nope.js",
        "/vendor/fonts/nope.woff2",
        "/vendor/fonts%2F..%2F..%2FCargo.toml",
        "/kit/other.js",
    ] {
        let (status, _, _) = fetch(&app, path).await;
        assert_eq!(status, 404, "{path}");
    }
    app.shutdown().await;
}

const SAMPLE: &str = "/look-sample?background=%230a1020&primary=%232dd4bf&accent=%23fb923c\
                      &text=%23ffffff&font=poppins&style=grid&energy=dinamis";

#[tokio::test]
async fn the_look_sample_needs_no_session_and_is_sandboxed() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let (status, headers, body) = fetch(&app, SAMPLE).await;
    assert_eq!(status, 200);
    assert!(header(&headers, "content-type").starts_with("text/html"));
    let csp = header(&headers, "content-security-policy");
    for directive in [
        "sandbox allow-scripts",
        "default-src 'self'",
        "connect-src 'none'",
        "font-src 'self'",
    ] {
        assert!(csp.contains(directive), "{csp}");
    }
    assert!(!csp.contains("allow-same-origin"), "{csp}");
    // A Scene in the Look that was asked for: a kit template whose style
    // module comes from the same query.
    assert!(body.contains("from 'kit'"), "{body}");
    assert!(body.contains("/look-sample/style.js?"), "{body}");

    let style = SAMPLE.replace("/look-sample?", "/look-sample/style.js?");
    let (status, headers, module) = fetch(&app, &style).await;
    assert_eq!(status, 200);
    assert_eq!(header(&headers, "content-type"), "text/javascript");
    assert_eq!(header(&headers, "access-control-allow-origin"), "*");
    for needle in [
        "#0a1020", "#2dd4bf", "#fb923c", "Poppins", "grid", "dinamis",
    ] {
        assert!(module.contains(needle), "{needle} not in {module}");
    }
    app.shutdown().await;
}

#[tokio::test]
async fn the_look_sample_refuses_a_colour_that_is_not_a_colour() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    for path in [
        "/look-sample?primary=blue",
        "/look-sample?text=%23ffffff%22%3Balert(1)",
        "/look-sample?font=comic-sans",
        "/look-sample/style.js?primary=blue",
    ] {
        let (status, _, _) = fetch(&app, path).await;
        assert_eq!(status, 400, "{path}");
    }
    // Without any query it shows the default preset.
    let (status, _, _) = fetch(&app, "/look-sample").await;
    assert_eq!(status, 200);
    app.shutdown().await;
}
