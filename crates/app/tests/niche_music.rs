//! Smoke tests: the Niche Editor's *Musik & SFX* tab (S5-01 `lab9Q`)
//! renders what Studio holds and saving reaches Studio. Where music comes
//! from, ducking, and Sound Effects are tested at the Studio and Compositor
//! seams.

mod common;

use common::{request, request_json, signed_in_cookie, start_serve};
use db::testing::TestDb;
use serde_json::json;
use studio::{Ducking, MusicMode, MusicSettings, NicheId, NicheSettings, Studio};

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

fn music_path(id: NicheId) -> String {
    format!("/niche/{}/musik", id.get())
}

#[tokio::test]
async fn the_music_tab_shows_the_source_choices_and_the_ducking_level() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    studio
        .edit_music_settings(
            id,
            MusicSettings {
                source: MusicMode::Generated,
                ducking: Ducking::decibels_down(24),
            },
        )
        .await
        .unwrap();

    let reply = request(&app, "GET", &music_path(id), Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="lab9Q""#), "{html}");
    assert!(html.contains("Horor Urban Legend"));
    for choice in [
        "Generate AI, library sebagai cadangan",
        "Hanya generate AI",
        "Hanya library lokal",
    ] {
        assert!(html.contains(choice), "{choice}");
    }
    // A 60 s Niche: generated music is about $0.15 a video.
    assert!(html.contains("≈ $0.15/video"), "{html}");
    assert!(html.contains("Belum ada folder library"), "{html}");
    assert!(html.contains("−24 dB"), "{html}");
    assert!(
        html.contains(r#"data-pencil-id="btVkW""#),
        "timeline preview"
    );
    assert!(html.contains("Pratinjau musik terakhir"));
    app.shutdown().await;
}

#[tokio::test]
async fn the_music_tab_shows_the_sound_effect_switch_and_examples() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;

    let reply = request(&app, "GET", &music_path(id), Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="x2Nmx""#), "{html}");
    assert!(html.contains("Aktifkan Sound Effect"), "{html}");
    assert!(html.contains("ElevenLabs SFX · ≈ $0.02 per efek"), "{html}");
    assert!(
        html.contains(r#"aria-checked="true""#),
        "on for a new Niche"
    );
    assert!(
        html.contains("Belum ada Story dengan Sound Effect"),
        "{html}"
    );
    assert!(
        html.contains(r#"data-pencil-id="pW2a0""#),
        "SFX timeline row"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn the_other_niche_tabs_link_to_the_music_tab() {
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
            .contains(&format!(r#"href="{}""#, music_path(id))),
        "{general:?}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn saving_the_music_tab_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;

    let saved = save(
        &app,
        &session,
        id,
        &json!({ "mode": "Generated", "ducking_db": 12, "sound_effects": false }),
    )
    .await;

    assert_eq!(saved.status, 200, "{saved:?}");
    assert!(saved.body.contains("Saved"), "{saved:?}");
    assert_eq!(
        studio.niche(id).await.unwrap().unwrap().music,
        MusicSettings {
            source: MusicMode::Generated,
            ducking: Ducking::decibels_down(12),
        }
    );
    assert!(!studio.niche(id).await.unwrap().unwrap().sound_effects);

    let refused = save(
        &app,
        &session,
        id,
        &json!({ "mode": "Library", "ducking_db": 40, "sound_effects": true }),
    )
    .await;
    assert!(refused.body.contains("Ducking"), "{refused:?}");
    assert!(refused.body.contains("MusicLibrary"), "{refused:?}");
    // Nothing is saved from a refused form.
    assert!(!studio.niche(id).await.unwrap().unwrap().sound_effects);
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
        "/api/niche/music/save",
        session,
        &json!({ "id": id.get(), "form": form }),
    )
    .await
}
