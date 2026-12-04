//! Smoke tests: the Niche Editor's *Jadwal* tab (S2-05 `EEg8M`) renders
//! the Schedule Studio holds with its upcoming runs, and saving reaches
//! Studio. Schedules firing is tested at the Studio seam.

mod common;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use serde_json::json;
use studio::{Days, GateMode, NicheId, NicheSettings, ReviewGateSettings, Schedule, Studio};
use time::Time;

async fn studio(url: &str) -> Studio {
    Studio::new(db::connect(url).await.expect("connect"))
}

async fn horror(studio: &Studio) -> NicheId {
    studio
        .create_niche(NicheSettings {
            name: "Horor Urban Legend".into(),
            content_direction: "Kisah horor dan urban legend Indonesia.".into(),
            ..NicheSettings::default()
        })
        .await
        .unwrap()
}

fn schedule_path(id: NicheId) -> String {
    format!("/niche/{}/jadwal", id.get())
}

#[tokio::test]
async fn the_schedule_tab_shows_the_schedule_and_its_upcoming_runs() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    studio
        .edit_schedule(
            id,
            Schedule {
                enabled: true,
                days: Days::EVERY_DAY,
                start: Time::from_hms(6, 0, 0).unwrap(),
                videos_per_day: 2,
            },
        )
        .await
        .unwrap();
    studio
        .edit_review_gates(
            id,
            ReviewGateSettings {
                idea: GateMode::Autopilot,
                story: GateMode::Autopilot,
                ..ReviewGateSettings::default()
            },
        )
        .await
        .unwrap();

    let reply = request(&app, "GET", &schedule_path(id), Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="EEg8M""#), "{html}");
    assert!(html.contains("Horor Urban Legend"));
    assert!(html.contains("Jadwal aktif"));
    assert!(
        html.contains(r#"aria-checked="true""#),
        "the Schedule is on"
    );
    for day in ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"] {
        assert!(html.contains(&format!(">{day}<")), "{day}");
    }
    assert!(html.contains("WIB (Asia/Jakarta)"));
    // Every day at 06:00: four upcoming runs, each at 06:00.
    assert!(html.contains("Berikutnya"));
    assert_eq!(
        html.matches(r#"data-pencil-id="lG3ez""#).count(),
        4,
        "{html}"
    );
    assert!(
        html.contains("Idea &amp; Story Gate di Autopilot"),
        "{html}"
    );
    assert!(html.contains("sampai Storyboard Gate"));
    assert!(html.contains("Monthly Spending Limit"));
    assert!(html.contains(r#"start\":\"06:00\""#), "{html}");
    assert!(html.contains(r#"videos_per_day\":\"2\""#), "{html}");
    app.shutdown().await;
}

#[tokio::test]
async fn the_other_niche_tabs_link_to_the_schedule_tab() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let id = horror(&studio(&test_db.url).await).await;

    let general = request(
        &app,
        "GET",
        &format!("/niche/{}", id.get()),
        Some(&session),
        &[],
    )
    .await;

    assert!(
        general
            .body
            .contains(&format!(r#"href="{}""#, schedule_path(id))),
        "{general:?}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn saving_the_schedule_tab_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    let mut form = json!({
        "enabled": true,
        "days": [true, false, true, false, true, false, false],
        "start": "21:30",
        "videos_per_day": "3",
    });

    let saved = save(&app, &session, id, &form).await;

    assert_eq!(saved.status, 200, "{saved:?}");
    assert!(saved.body.contains("Saved"), "{saved:?}");
    let schedule = studio.schedule(id).await.unwrap().unwrap();
    assert_eq!(
        schedule.schedule,
        Schedule {
            enabled: true,
            days: Days::of([
                time::Weekday::Monday,
                time::Weekday::Wednesday,
                time::Weekday::Friday
            ]),
            start: Time::from_hms(21, 30, 0).unwrap(),
            videos_per_day: 3,
        }
    );
    assert_eq!(schedule.upcoming.len(), 4);

    form["start"] = json!("jam enam");
    let refused = save(&app, &session, id, &form).await;
    assert!(refused.body.contains("Start"), "{refused:?}");
    form["start"] = json!("06:00");
    form["days"] = json!([false, false, false, false, false, false, false]);
    let refused = save(&app, &session, id, &form).await;
    assert!(refused.body.contains("Days"), "{refused:?}");
    app.shutdown().await;
}

async fn save(
    app: &app::Running,
    session: &str,
    id: NicheId,
    form: &serde_json::Value,
) -> common::Reply {
    request_json(
        app,
        "/api/niche/schedule/save",
        session,
        &json!({ "id": id.get(), "form": form }),
    )
    .await
}
