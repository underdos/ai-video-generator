//! Smoke tests: the Niche Editor's *Review Gate* tab (S2-04 `dRqvB`)
//! renders what Studio holds and saving reaches Studio. Autopilot itself is
//! tested at the Studio seam.

mod common;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use serde_json::json;
use studio::{GateMode, NicheId, NicheSettings, ReviewGateSettings, Studio};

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

fn review_gates_path(id: NicheId) -> String {
    format!("/niche/{}/review-gate", id.get())
}

#[tokio::test]
async fn the_review_gate_tab_shows_each_gates_mode_and_the_research_settings() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    studio
        .edit_review_gates(
            id,
            ReviewGateSettings {
                idea: GateMode::Autopilot,
                story: GateMode::Autopilot,
                storyboard: GateMode::Manual,
                coded_scenes: GateMode::Autopilot,
                idea_backlog_days: 3,
                novelty_threshold: 55,
            },
        )
        .await
        .unwrap();

    let reply = request(&app, "GET", &review_gates_path(id), Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="dRqvB""#), "{html}");
    assert!(html.contains("Horor Urban Legend"));
    for gate in [
        "Idea Gate",
        "Story Gate",
        "Storyboard Gate",
        "Coded Scenes Gate",
    ] {
        assert!(html.contains(gate), "{gate}");
    }
    // Idea, Story and Coded Scenes on Autopilot, Storyboard on Manual: one
    // pressed segment per gate.
    let pressed: Vec<&str> = html
        .split("<button")
        .skip(1)
        .filter(|tag| tag.contains(r#"aria-pressed="true""#))
        .filter_map(|tag| tag.split("</button>").next())
        .collect();
    assert_eq!(pressed.len(), 4, "{pressed:?}");
    assert!(pressed[0].contains("Autopilot"));
    assert!(pressed[1].contains("Autopilot"));
    assert!(pressed[2].contains("Manual"));
    assert!(pressed[3].contains("Autopilot"));
    assert!(html.contains("Autopilot tetap berhenti untuk keputusan biaya"));
    // The fields fill in from the page's data on hydration.
    assert!(html.contains("Kedaluwarsa Cadangan Ide (hari)"));
    assert!(html.contains(r#"idea_backlog_days\":\"3\""#), "{html}");
    assert!(html.contains(r#"novelty_threshold\":\"55\""#), "{html}");
    app.shutdown().await;
}

#[tokio::test]
async fn the_other_niche_tabs_link_to_the_review_gate_tab() {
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
            .contains(&format!(r#"href="{}""#, review_gates_path(id))),
        "{general:?}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn saving_the_review_gate_tab_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    let mut form = json!({
        "idea_autopilot": true,
        "story_autopilot": false,
        "storyboard_autopilot": true,
        "coded_scenes_autopilot": true,
        "idea_backlog_days": "2",
        "novelty_threshold": "60",
    });

    let saved = save(&app, &session, id, &form).await;

    assert_eq!(saved.status, 200, "{saved:?}");
    assert!(saved.body.contains("Saved"), "{saved:?}");
    assert_eq!(
        studio.niche(id).await.unwrap().unwrap().review_gates,
        ReviewGateSettings {
            idea: GateMode::Autopilot,
            story: GateMode::Manual,
            storyboard: GateMode::Autopilot,
            coded_scenes: GateMode::Autopilot,
            idea_backlog_days: 2,
            novelty_threshold: 60,
        }
    );

    form["idea_backlog_days"] = json!("90");
    form["novelty_threshold"] = json!("banyak");
    let refused = save(&app, &session, id, &form).await;
    assert!(refused.body.contains("NoveltyThreshold"), "{refused:?}");
    form["novelty_threshold"] = json!("60");
    let refused = save(&app, &session, id, &form).await;
    assert!(refused.body.contains("IdeaBacklogDays"), "{refused:?}");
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
        "/api/niche/review-gates/save",
        session,
        &json!({ "id": id.get(), "form": form }),
    )
    .await
}
