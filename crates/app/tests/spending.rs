//! The spending page (S4-04 `FFO24`), the Monthly Spending Limit form, and
//! the limit-reached state of the dashboard and sidebar (S4-05 `HRRE0`)
//! reach Studio. What they show is tested at the Studio seam.

mod common;

use std::sync::Arc;

use common::{request, signed_in_cookie, start_serve};
use db::testing::TestDb;
use providers::stand_in::StandInWriter;
use providers::{Cost, Providers};
use studio::{
    AssetStore, NicheSettings, ProductionId, ProductionStatus, StartProduction, Step, Studio, Usd,
};

/// A Studio on the app's database whose real providers are stand-ins, the
/// writer charging 2¢ per call.
async fn priced_studio(url: &str, assets: &std::path::Path) -> Studio {
    let writer = StandInWriter::new();
    writer.script().charge(Cost::from_cents(2));
    Studio::new(db::connect(url).await.expect("connect"))
        .with_assets(AssetStore::new(assets))
        .with_providers(Providers {
            writer: Arc::new(writer),
            ..Providers::stand_ins()
        })
}

fn temp_assets() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("spending-page-{}", uuid::Uuid::new_v4()))
}

/// A real Production of a new Niche, run to the Story Gate: 4¢ spent.
async fn at_story_gate(studio: &Studio) -> ProductionId {
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );
    id
}

#[tokio::test]
async fn the_spending_page_shows_the_month_the_limit_and_the_breakdowns() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let assets = temp_assets();
    let studio = priced_studio(&test_db.url, &assets).await;
    at_story_gate(&studio).await;

    let reply = request(&app, "GET", "/pengeluaran", Some(&session), &[]).await;

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="FFO24""#), "{html}");
    assert!(html.contains("dari Monthly Spending Limit $150"), "{html}");
    // The limit field's value (bound in the browser) comes with the page data.
    assert!(html.contains("150.00"), "{html}");
    assert!(html.contains("$0.04 · 1 video"), "{html}");
    assert!(html.contains("Anthropic · riset, Story, QC"), "{html}");
    assert!(html.contains("YouTube Data API"), "{html}");
    assert!(html.contains("Penunggu Jembatan Ancol"), "{html}");
    // The sidebar's Spending Meter, on every studio page.
    assert!(html.contains(r#"data-pencil-id="L0Y1dt""#), "{html}");
    assert!(html.contains("$0 / $150"), "{html}");
}

#[tokio::test]
async fn the_limit_form_saves_a_positive_amount_and_refuses_others() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.unwrap());

    let zero = request(
        &app,
        "POST",
        "/api/spending/limit",
        Some(&session),
        &[("limit", "0")],
    )
    .await;
    let raised = request(
        &app,
        "POST",
        "/api/spending/limit",
        Some(&session),
        &[("limit", "250.50")],
    )
    .await;
    let limit = studio.monthly_spending().await.unwrap().limit;

    app.shutdown().await;
    assert_eq!(zero.status, 200, "{}", zero.body);
    assert_eq!(zero.body, r#""Invalid""#);
    assert_eq!(raised.body, r#""Saved""#);
    assert_eq!(limit, Usd::from_cents(25_050));
}

#[tokio::test]
async fn a_reached_limit_shows_the_banner_paused_badges_and_a_red_meter() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let assets = temp_assets();
    let studio = priced_studio(&test_db.url, &assets).await;
    let id = at_story_gate(&studio).await;
    studio
        .set_monthly_spending_limit(Usd::from_cents(4))
        .await
        .unwrap();
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let dashboard = request(&app, "GET", "/", Some(&session), &[]).await.body;
    let detail = request(
        &app,
        "GET",
        &format!("/produksi/{}", id.get()),
        Some(&session),
        &[],
    )
    .await
    .body;

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert!(
        dashboard.contains("Monthly Spending Limit tercapai — semua produksi dihentikan"),
        "{dashboard}"
    );
    assert!(
        dashboard.contains("1 Produksi berjalan dijeda"),
        "{dashboard}"
    );
    assert!(dashboard.contains("Naikkan batas"), "{dashboard}");
    assert!(dashboard.contains("Batas tercapai"), "{dashboard}");
    assert!(dashboard.contains("Dijeda · batas"), "{dashboard}");
    assert!(dashboard.contains("$0 / $0.04"), "{dashboard}");
    assert!(
        dashboard.contains("text-[color:var(--danger)]\">$0 / $0.04"),
        "the meter turns red: {dashboard}"
    );
    assert!(detail.contains("Dijeda · batas"), "{detail}");
}
