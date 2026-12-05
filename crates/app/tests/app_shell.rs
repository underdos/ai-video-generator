//! The server renders the Leptos app shell: Sidebar (pen.dev `ZZSDG`) and
//! Top Bar (pen.dev `ySovT`), styled by the Tailwind stylesheet.

mod common;

use common::{request, signed_in_cookie, start_serve};
use db::testing::TestDb;

#[tokio::test]
async fn home_page_renders_sidebar_and_top_bar() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/", Some(&session), &[]).await;
    let (status, html) = (reply.status, reply.body);

    assert_eq!(status, 200);
    // Document basics: Indonesian UI, the cargo-leptos stylesheet and hydration bundle.
    assert!(html.contains(r#"<html lang="id""#), "{html}");
    assert!(html.contains("/pkg/ai-video-generator.css"), "{html}");
    assert!(html.contains("/pkg/ai-video-generator.js"), "{html}");

    // Sidebar: brand and the five Nav Items, in design order.
    assert!(html.contains(r#"data-pencil-id="ZZSDG""#), "{html}");
    assert!(html.contains("AI Video Studio"));
    assert_in_order(
        &html,
        &[
            "Produksi",
            "Niche",
            "Cadangan Ide",
            "Pengeluaran",
            "Pengaturan",
        ],
    );
    // The current page's Nav Item is marked active.
    assert!(html.contains(r#"aria-current="page""#), "{html}");

    // Top Bar: breadcrumb, page title, and the primary action.
    assert!(html.contains(r#"data-pencil-id="ySovT""#), "{html}");
    assert!(html.contains("Semua"));
    assert!(html.contains("Produksi Baru"));

    app.shutdown().await;
}

#[tokio::test]
async fn unknown_path_is_not_found() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/does-not-exist", Some(&session), &[]).await;

    assert_eq!(reply.status, 404);
    app.shutdown().await;
}

fn assert_in_order(haystack: &str, needles: &[&str]) {
    let mut from = 0;
    for needle in needles {
        let at = haystack[from..]
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} missing or out of order in:\n{haystack}"));
        from += at + needle.len();
    }
}
