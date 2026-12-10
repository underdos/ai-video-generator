//! The `work` role runs Productions through Studio, and the Production
//! screens (S1-10 `lkV41`, S1-14 `O1sOtF`) reach Studio. Pipeline
//! behaviour itself is tested at the Studio seam.

mod common;

use std::sync::Arc;
use std::time::Duration;

use app::{Config, Role};
use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use providers::keys::StandInKeyValidator;
use providers::stand_in::{StandInImages, StandInSpeech};
use providers::{Cost, Provider, ProviderError, Providers};
use serde_json::json;
use studio::{
    AssetStore, ManualClock, MasterKey, NicheSettings, ProductionStatus, StartProduction, Step,
    Studio, Usd,
};

async fn studio(url: &str) -> Studio {
    Studio::new(db::connect(url).await.expect("connect"))
}

async fn short_niche(studio: &Studio) -> studio::NicheId {
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    studio
        .create_niche(settings)
        .await
        .expect("Niche is created")
}

#[tokio::test]
async fn the_work_role_runs_a_dry_run_to_its_final_video() {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let data_dir = config.data_dir.clone();
    let app = app::start(config, Role::Work).await.expect("app starts");
    let studio = studio(&test_db.url).await;
    let niche = short_niche(&studio).await;

    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Bus hantu jurusan Bekasi".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    let production = loop {
        let production = studio.production(id).await.unwrap().unwrap();
        // A Dry Run waits at every Review Gate like a real Production.
        if production.status == ProductionStatus::Waiting && production.step == Step::Storyboard {
            studio.approve_storyboard(id).await.unwrap();
            continue;
        }
        if production.status == ProductionStatus::Waiting && production.step == Step::Story {
            studio.approve_story(id).await.unwrap();
            continue;
        }
        let finished = matches!(
            production.status,
            ProductionStatus::Done | ProductionStatus::Failed
        );
        if finished || tokio::time::Instant::now() > deadline {
            break production;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    app.shutdown().await;
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let video = data_dir.join(format!("productions/{}/final.mp4", id.get()));
    let probe = compositor::Compositor::default().probe(&video).await;
    let _ = std::fs::remove_dir_all(&data_dir);
    assert_eq!(probe.unwrap().height, 1920);
}

#[tokio::test]
async fn the_new_production_modal_offers_every_niche_and_a_dry_run() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    short_niche(&studio(&test_db.url).await).await;

    let reply = request(&app, "GET", "/produksi/baru", Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="xbtjG""#), "{html}");
    assert!(html.contains("Produksi Baru"));
    assert!(html.contains("Horor Urban Legend"));
    assert!(html.contains("Format (default dari Niche)"));
    assert!(html.contains(r#"data-pencil-id="wq3uo""#));
    assert!(html.contains("Dry Run"));
    assert!(html.contains("Mulai Produksi"));
    app.shutdown().await;
}

#[tokio::test]
async fn the_production_list_links_to_the_new_production_modal() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/", Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    assert!(
        reply.body.contains(r#"href="/produksi/baru""#),
        "{}",
        reply.body
    );
    app.shutdown().await;
}

#[tokio::test]
async fn starting_from_the_modal_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let niche = short_niche(&studio).await;

    let reply = request_json(
        &app,
        "/api/production/start",
        &session,
        &json!({ "form": {
            "niche_id": niche.get(),
            "idea": "Bus hantu jurusan Bekasi",
            "override_format": true,
            "aspect_ratio": "16:9",
            "duration_seconds": 30,
            "video_budget": "1.50",
            "narrator_voice_id": "pNInz6obpgDQGcFmaJgB",
            "narrator_voice_name": "Sari",
            "dry_run": true,
        }}),
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    let outcome: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
    let id = outcome["Started"]["id"].as_i64().expect("Started");
    let production = studio.production(id.into()).await.unwrap().unwrap();
    assert_eq!(production.idea, "Bus hantu jurusan Bekasi");
    assert!(production.dry_run);
    assert_eq!(production.format.duration_seconds, 30);
    assert_eq!(production.format.aspect_ratio.to_string(), "16:9");
    assert_eq!(
        production.narrator_voice,
        Some(studio::NarratorVoice {
            id: "elevenlabs:pNInz6obpgDQGcFmaJgB".into(),
            name: "Sari".into(),
        })
    );
    app.shutdown().await;
}

#[tokio::test]
async fn starting_without_an_idea_marks_the_idea_field() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let niche = short_niche(&studio(&test_db.url).await).await;

    let reply = request_json(
        &app,
        "/api/production/start",
        &session,
        &json!({ "form": {
            "niche_id": niche.get(),
            "idea": " ",
            "override_format": false,
            "aspect_ratio": "9:16",
            "duration_seconds": 15,
            "video_budget": "3.00",
            "dry_run": false,
        }}),
    )
    .await;

    assert_eq!(reply.status, 200, "{}", reply.body);
    let outcome: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
    assert_eq!(outcome, json!({ "Invalid": ["Idea"] }));
    app.shutdown().await;
}

#[tokio::test]
async fn the_detail_page_shows_every_pipeline_step_and_the_status() {
    let test_db = TestDb::create().await;
    // `serve` only: no worker, so the Production stays queued.
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let niche = short_niche(&studio).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Rumah kosong di Menteng".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();

    let path = format!("/produksi/{}", id.get());
    let reply = request(&app, "GET", &path, Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="O1sOtF""#), "{html}");
    assert!(html.contains("Rumah kosong di Menteng"));
    assert_eq!(html.matches(r#"data-pencil-id="s9yvTh""#).count(), 10);
    for title in [
        "Idea",
        "Story",
        "Rekaman",
        "Suara",
        "Storyboard",
        "Visual Scene",
        "Render",
        "Background Music",
        "Penggabungan",
        "Publish Kit",
    ] {
        assert!(html.contains(title), "missing step {title}");
    }
    assert!(html.contains("Berjalan · Dry Run"));
    assert!(html.contains("Horor Urban Legend"));
    assert!(html.contains("9:16 · 15 dtk"));
    assert!(html.contains("$0.00 / $3.00"));
    app.shutdown().await;
}

#[tokio::test]
async fn the_detail_page_shows_voicing_progress_and_then_the_voiced_duration() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    // The second Line's voice fails once, so voicing stops halfway.
    let speech = StandInSpeech::new();
    speech.script().pass_next(1);
    speech
        .script()
        .fail_next(1, ProviderError::retryable("503 from ElevenLabs"));
    let assets = std::env::temp_dir().join(format!("voicing-page-{}", uuid::Uuid::new_v4()));
    let clock = ManualClock::starting_now();
    let studio = studio(&test_db.url)
        .await
        .with_clock(clock.clone())
        .with_assets(AssetStore::new(&assets))
        .with_providers(Providers {
            speech: Arc::new(speech),
            ..Providers::stand_ins()
        });
    let niche = short_niche(&studio).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Rumah kosong di Menteng".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    let path = format!("/produksi/{}", id.get());

    studio.work_until_idle().await.unwrap();
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let halfway = request(&app, "GET", &path, Some(&session), &[]).await.body;
    let lines = studio
        .production_voicing(id)
        .await
        .unwrap()
        .expect("a Story")
        .lines;

    clock.advance(time::Duration::minutes(1));
    studio.work_until_idle().await.unwrap();
    let done = request(&app, "GET", &path, Some(&session), &[]).await.body;

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert!(halfway.contains("Membuat suara"), "{halfway}");
    assert!(
        halfway.contains(&format!("Line 1 dari {lines}")),
        "{halfway}"
    );
    let percent = 100 / lines;
    assert!(
        halfway.contains(&format!(r#"aria-valuenow="{percent}""#)),
        "{halfway}"
    );
    assert!(done.contains("Suara dibuat"), "{done}");
    assert!(done.contains(&format!("{lines} Line · 0:1")), "{done}");
    assert!(done.contains("(target 0:15, dalam toleransi)"), "{done}");
}

#[tokio::test]
async fn an_unknown_production_shows_not_found() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;

    let reply = request(&app, "GET", "/produksi/424242", Some(&session), &[]).await;

    assert!(
        reply.body.contains("Produksi tidak ditemukan"),
        "{}",
        reply.body
    );
    app.shutdown().await;
}

#[tokio::test]
async fn a_failed_production_shows_its_failing_step_and_retries_from_it() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let speech = StandInSpeech::new();
    speech
        .script()
        .fail_next(1, ProviderError::fatal("401: invalid API key"));
    let assets = std::env::temp_dir().join(format!("failed-page-{}", uuid::Uuid::new_v4()));
    let studio = studio(&test_db.url)
        .await
        .with_assets(AssetStore::new(&assets))
        .with_providers(Providers {
            speech: Arc::new(speech),
            ..Providers::stand_ins()
        });
    let niche = short_niche(&studio).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Rumah kosong di Menteng".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let path = format!("/produksi/{}", id.get());

    let failed = request(&app, "GET", &path, Some(&session), &[]).await.body;
    let retried = request(
        &app,
        "POST",
        "/api/production/retry",
        Some(&session),
        &[("id", &id.get().to_string())],
    )
    .await;
    let production = studio.production(id).await.unwrap().unwrap();

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert!(failed.contains(r#"data-pencil-id="qDEr3""#), "{failed}");
    assert!(failed.contains("Suara gagal"), "{failed}");
    assert!(failed.contains("401: invalid API key"), "{failed}");
    assert!(failed.contains("langkah: voices"), "{failed}");
    assert!(failed.contains("Coba lagi dari Suara"), "{failed}");
    assert_eq!(retried.status, 200, "{}", retried.body);
    assert_eq!(retried.body, "true");
    assert_eq!(production.status, ProductionStatus::Running);
    assert_eq!(production.step, Step::Voices);
}

#[tokio::test]
async fn a_production_out_of_credit_shows_kredit_habis_with_the_account_and_a_way_on() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let images = StandInImages::new();
    images.script().pass_next(1);
    images.script().fail_next(
        1,
        ProviderError::out_of_credit(
            Provider::Fal,
            "fal.ai: 403 Forbidden: User is locked. Reason: Exhausted balance.",
        ),
    );
    let assets = std::env::temp_dir().join(format!("credit-page-{}", uuid::Uuid::new_v4()));
    let studio = studio(&test_db.url)
        .await
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new())
        .with_assets(AssetStore::new(&assets))
        .with_providers(Providers {
            images: Arc::new(images),
            ..Providers::stand_ins()
        });
    studio
        .add_provider_account(Provider::Fal, "Pribadi", "fal-pribadi-3f9a1c0d", None)
        .await
        .unwrap();
    let niche = short_niche(&studio).await;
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
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let path = format!("/produksi/{}", id.get());

    let page = request(&app, "GET", &path, Some(&session), &[]).await.body;

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert!(page.contains(r#"data-pencil-id="w5YWW""#), "{page}");
    assert!(
        page.contains("fal.ai: saldo akun “Pribadi” habis"),
        "{page}"
    );
    assert!(
        page.contains("403 Forbidden: User is locked. Reason: Exhausted balance."),
        "{page}"
    );
    assert!(
        page.contains("langkah: storyboard · Scene 2 dari "),
        "{page}"
    );
    assert!(page.contains("Produksi lanjut dari Scene 2"), "{page}");
    assert!(page.contains("Coba lagi dari Storyboard"), "{page}");
    assert!(page.contains("Buka API Keys"), "{page}");
    assert!(page.contains(">Kredit habis<"), "{page}");
}

#[tokio::test]
async fn a_production_paused_for_a_budget_decision_shows_the_numbers_and_takes_a_raise() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    // Stills cost 4 cents each: four of them are over a $0.10 Video Budget.
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let assets = std::env::temp_dir().join(format!("budget-page-{}", uuid::Uuid::new_v4()));
    let studio = studio(&test_db.url)
        .await
        .with_assets(AssetStore::new(&assets))
        .with_providers(Providers {
            images: Arc::new(images),
            ..Providers::stand_ins()
        });
    let niche = short_niche(&studio).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Rumah kosong di Menteng".into(),
            format: None,
            video_budget: Some(Usd::from_cents(10)),
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let path = format!("/produksi/{}", id.get());

    let paused = request(&app, "GET", &path, Some(&session), &[]).await.body;
    let too_low = request_json(
        &app,
        "/api/production/budget",
        &session,
        &json!({ "id": id.get(), "choice": { "Raise": { "cents": 15 } } }),
    )
    .await;
    let raised = request_json(
        &app,
        "/api/production/budget",
        &session,
        &json!({ "id": id.get(), "choice": { "Raise": { "cents": 50 } } }),
    )
    .await;
    let production = studio.production(id).await.unwrap().unwrap();

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert!(paused.contains(r#"data-pencil-id="jZt6w""#), "{paused}");
    assert!(
        paused.contains("Video Budget tidak cukup, bahkan setelah Downgrade"),
        "{paused}"
    );
    assert!(paused.contains("Dijeda · biaya"), "{paused}");
    assert!(paused.contains("Keputusan biaya"), "{paused}");
    assert!(paused.contains("0 dari 4"), "{paused}");
    assert!(paused.contains("Lanjutkan dengan $0.50"), "{paused}");
    assert!(
        paused.contains("Jadi $0.50. Default Niche tetap $3.00."),
        "{paused}"
    );
    assert!(
        paused.contains("Kembali ke Story Gate dan persingkat"),
        "{paused}"
    );
    assert!(
        paused.contains("Biaya terpakai $0.16 tidak kembali."),
        "{paused}"
    );
    assert!(
        !paused.contains("Buka Storyboard Gate"),
        "not the Storyboard Gate: {paused}"
    );
    assert_eq!(too_low.status, 200, "{}", too_low.body);
    assert_eq!(too_low.body, r#""BudgetTooLow""#);
    assert_eq!(raised.body, r#""Decided""#);
    assert_eq!(production.video_budget, Usd::from_cents(50));
    assert_eq!(production.budget_pause, None);
}

#[tokio::test]
async fn a_failed_quality_check_shows_each_scene_and_takes_the_operators_answer() {
    use providers::stand_in::StandInQuality;
    use studio::{NicheStyle, QualityCheckSettings};

    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    // The Hook's Motion Clip and then its Animated Still find defects.
    let quality = StandInQuality::new();
    quality.find_defects_next(2, &["tangan cacat"]);
    let assets = std::env::temp_dir().join(format!("quality-page-{}", uuid::Uuid::new_v4()));
    let studio = studio(&test_db.url)
        .await
        .with_assets(AssetStore::new(&assets))
        .with_providers(Providers {
            quality: Arc::new(quality),
            ..Providers::stand_ins()
        });
    let niche = short_niche(&studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                quality_check: QualityCheckSettings {
                    enabled: true,
                    max_attempts: 1,
                },
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Rumah kosong di Menteng".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    studio.approve_storyboard(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let path = format!("/produksi/{}", id.get());

    let paused = request(&app, "GET", &path, Some(&session), &[]).await.body;
    let accepted = request_json(
        &app,
        "/api/production/quality",
        &session,
        &json!({ "id": id.get(), "choice": "Accept" }),
    )
    .await;
    let again = request_json(
        &app,
        "/api/production/quality",
        &session,
        &json!({ "id": id.get(), "choice": "Accept" }),
    )
    .await;
    let production = studio.production(id).await.unwrap().unwrap();

    app.shutdown().await;
    let _ = std::fs::remove_dir_all(&assets);
    assert!(paused.contains(r#"data-pencil-id="yghNi""#), "{paused}");
    assert!(paused.contains("Quality Check per Scene"), "{paused}");
    assert!(
        paused.contains("Claude vision · maks 1 percobaan"),
        "{paused}"
    );
    assert!(paused.contains("S1 · Animated Still"), "{paused}");
    assert!(
        paused.contains("#1 tangan cacat · #2 tangan cacat"),
        "{paused}"
    );
    assert!(paused.contains("Menunggu"), "{paused}");
    assert!(
        paused.contains("Scene 1 gagal Quality Check, juga sebagai Animated Still"),
        "{paused}"
    );
    assert!(paused.contains("Buat ulang still"), "{paused}");
    assert!(paused.contains(r#"data-pencil-id="vWDP5""#), "{paused}");
    assert!(paused.contains("Dijeda · QC"), "{paused}");
    assert_eq!(accepted.status, 200, "{}", accepted.body);
    assert_eq!(accepted.body, r#""Decided""#);
    assert_eq!(again.body, r#""NotPaused""#);
    assert_eq!(production.status, ProductionStatus::Running, "back to work");
}

#[tokio::test]
async fn the_detail_page_of_a_coded_production_shows_its_render_ratio_and_resolution() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let niche = short_niche(&studio).await;
    studio
        .edit_niche_style(
            niche,
            studio::NicheStyle {
                visual_source: studio::VisualSource::Coded,
                ..studio::NicheStyle::default()
            },
        )
        .await
        .unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Rumah kosong di Menteng".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    let pool = db::connect(&test_db.url).await.expect("connect");
    let path = format!("/produksi/{}", id.get());

    // Before the Render step has chosen a resolution there is no card.
    let reply = request(&app, "GET", &path, Some(&session), &[]).await;
    assert!(!reply.body.contains("Kecepatan render"), "{}", reply.body);

    // Three Scenes: one rendered at 5.8x, one is a Title Card, one waits.
    sqlx::query(
        "INSERT INTO stories (production_id, title, mood, created_at, updated_at) \
         VALUES ($1, 'Judul', 'tegang', now(), now())",
    )
    .bind(id.get())
    .execute(&pool)
    .await
    .unwrap();
    for (position, clip, title_card, ratio) in [
        (0, true, false, Some(5.8)),
        (1, true, true, Some(4.0)),
        (2, false, false, None),
    ] {
        sqlx::query(
            "INSERT INTO scenes (production_id, position, visual_description, duration_ms, \
             coded_clip_asset, title_card, render_ratio) VALUES ($1, $2, 'v', 5000, $3, $4, $5)",
        )
        .bind(id.get())
        .bind(position)
        .bind(clip.then(|| format!("coded/scene-{position}.mp4")))
        .bind(title_card)
        .bind(ratio)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "UPDATE productions SET render_short_side = 720, render_basis_ratio = 12.0, \
         render_ratio = 5.0 WHERE id = $1",
    )
    .bind(id.get())
    .execute(&pool)
    .await
    .unwrap();

    let html = request(&app, "GET", &path, Some(&session), &[]).await.body;
    assert!(html.contains(r#"data-pencil-id="jGafs""#), "{html}");
    assert!(html.contains("Kecepatan render"));
    assert!(html.contains("5,0× durasi"), "{html}");
    assert!(
        html.contains("720p (render terakhir 12,0×, di atas 10×)"),
        "{html}"
    );
    assert!(html.contains("Satu render berjalan sekaligus"));
    // Not rendering at this moment (Scene 3 is only queued): the estimate
    // is the Scene's 5 s at 5x.
    assert!(html.contains("kurang dari 1 menit"), "{html}");
}
