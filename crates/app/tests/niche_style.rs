//! Smoke tests: the Niche Editor's *Gaya & Suara* tab (S1-08 `GnNQG`)
//! renders what Studio holds, lists Narrator voices from ElevenLabs (here a
//! mock server), and saving reaches Studio. The rules themselves are tested
//! at the Studio seam and the ElevenLabs adapter at Seam 2.

mod common;

use std::path::PathBuf;

use app::Config;
use common::{request, request_json, signed_in_cookie, start_serve, start_serve_with};
use db::testing::TestDb;
use providers::keys::{ProviderEndpoints, StandInKeyValidator};
use serde_json::json;
use studio::coded_look;
use studio::{
    CaptionStyle, MusicMode, MusicSettings, NarratorVoice, NicheId, NicheSettings, NicheStyle,
    Provider, QualityCheckSettings, Studio, VisualSource, VisualStyle,
};
use wiremock::matchers::{method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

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

/// A throwaway music library with two moods, removed when dropped.
struct Library(PathBuf);

impl Library {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("music-{}", uuid_like()));
        for track in ["tegang/hening.mp3", "tegang/langkah.mp3", "sedih/hujan.mp3"] {
            let file = root.join(track);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"ID3").unwrap();
        }
        Self(root)
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn uuid_like() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

fn style_path(id: NicheId) -> String {
    format!("/niche/{}/gaya-suara", id.get())
}

#[tokio::test]
async fn the_style_tab_shows_the_niches_style_and_music_library() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    let library = Library::new();
    studio
        .edit_niche_style(
            id,
            NicheStyle {
                visual_style: VisualStyle::AnimeNoir,
                caption_style: CaptionStyle::Karaoke,
                music_folder: Some(library.0.clone()),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();

    let reply = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(html.contains(r#"data-pencil-id="GnNQG""#), "{html}");
    assert!(html.contains("Horor Urban Legend"));
    for preset in [
        "Sinematik Gelap",
        "Ilustrasi Cat Air",
        "Anime Noir",
        "Foto Dokumenter",
    ] {
        assert!(html.contains(preset), "{preset}");
    }
    assert!(html.contains(r#"aria-pressed="true""#));
    assert!(html.contains("FLUX 1.1 Pro"));
    // The video model for Motion Clips can be chosen.
    let video_model = html
        .split("<select")
        .find(|tag| tag.contains(r#"name="video_model""#))
        .and_then(|tag| tag.split('>').next())
        .expect("a video model select");
    assert!(
        !video_model
            .split_whitespace()
            .any(|attribute| attribute == "disabled" || attribute.starts_with("disabled=")),
        "{video_model}"
    );
    assert!(html.contains("Kling 2.1 Standard"));
    assert!(html.contains("Tanpa Motion Clip"));
    // S7-03: both pickers group models by provider, each with its estimate.
    assert!(html.contains(r#"data-pencil-id="Wzui9""#), "{html}");
    assert!(html.contains(r#"data-pencil-id="hXFIy""#), "{html}");
    assert!(html.contains("FLUX.2 Dev · ≈$0.29/video"), "{html}");
    assert!(html.contains("Seedream 5.5 · ≈$0.25/video"), "{html}");
    assert!(
        html.contains("Seedance 1.0 Pro Fast · ≈$0.11/klip 5 dtk"),
        "{html}"
    );
    assert!(
        html.contains("Perkiraan untuk 10 still (3 dengan Character)"),
        "{html}"
    );
    // No fal.ai account is saved: its models are shown but disabled.
    let fal_groups: Vec<&str> = html
        .split("<optgroup")
        .skip(1)
        .filter_map(|tag| tag.split('>').next())
        .filter(|tag| tag.contains("fal.ai · Tambahkan akun di Pengaturan → API Keys"))
        .collect();
    assert_eq!(fal_groups.len(), 2, "image and video: {html}");
    assert!(
        fal_groups.iter().all(|tag| tag.contains("disabled")),
        "{fal_groups:?}"
    );
    // Captions on, Karaoke style.
    assert!(html.contains(r#"data-pencil-id="wq3uo""#));
    assert!(html.contains(r#"role="switch""#));
    assert!(html.contains(r#"aria-checked="true""#));
    assert!(html.contains("Karaoke"));
    assert!(html.contains("Aktifkan Quality Check"), "{html}");
    assert!(html.contains(r#"data-pencil-id="Vbjaz""#), "{html}");
    assert!(html.contains("Maks percobaan Motion Clip"), "{html}");
    // The music library with its track count and moods.
    assert!(html.contains(&library.0.display().to_string()));
    assert!(html.contains("3 track · mood: sedih 1, tegang 2"), "{html}");
    // Narrator voices are grouped by provider; one without a key links to
    // Settings.
    assert!(html.contains(r#"data-pencil-id="KKXaG""#), "{html}");
    assert!(html.contains(r#"data-pencil-id="hhSVo""#), "{html}");
    assert!(html.contains("Gratis F0"), "{html}");
    assert!(
        html.contains("Belum tersedia · simpan key ElevenLabs dulu"),
        "{html}"
    );
    assert!(
        html.contains("Belum tersedia · simpan key Azure Speech dulu"),
        "{html}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn the_general_tab_links_to_the_style_tab() {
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
    let style = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    assert!(
        general
            .body
            .contains(&format!(r#"href="{}""#, style_path(id))),
        "{general:?}"
    );
    assert!(
        style
            .body
            .contains(&format!(r#"href="/niche/{}""#, id.get())),
        "{style:?}"
    );
    app.shutdown().await;
}

#[tokio::test]
async fn the_model_pickers_name_the_providers_active_account() {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let master_key = config.master_key.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let keys = Studio::new(db::connect(&test_db.url).await.unwrap())
        .with_master_key(master_key)
        .with_key_validator(StandInKeyValidator::new());
    keys.add_provider_account(Provider::Fal, "Kantor", "fal-key-0123456789abcdef", None)
        .await
        .unwrap();
    let id = horror(&keys).await;

    let reply = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    let html = reply.body;
    let fal_groups: Vec<&str> = html
        .split("<optgroup")
        .skip(1)
        .filter_map(|tag| tag.split('>').next())
        .filter(|tag| tag.contains("fal.ai · akun aktif: Kantor"))
        .collect();
    assert_eq!(fal_groups.len(), 2, "image and video: {html}");
    assert!(
        fal_groups.iter().all(|tag| !tag.contains("disabled")),
        "{fal_groups:?}"
    );
}

#[tokio::test]
async fn the_image_picker_offers_nano_banana_2_under_google_gemini() {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let master_key = config.master_key.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.unwrap())
        .with_master_key(master_key)
        .with_key_validator(StandInKeyValidator::new());
    let id = horror(&studio).await;

    let without_account = request(&app, "GET", &style_path(id), Some(&session), &[]).await;
    studio
        .add_provider_account(
            Provider::Google,
            "Pribadi",
            "AIzaSyD-test-0123456789abcdefXk2Q",
            None,
        )
        .await
        .unwrap();
    let with_account = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    let google_group = |html: &str| -> String {
        html.split("<optgroup")
            .skip(1)
            .filter_map(|tag| tag.split('>').next())
            .find(|tag| tag.contains("Google Gemini"))
            .unwrap_or_else(|| panic!("a Google Gemini group: {html}"))
            .to_owned()
    };
    let disabled = google_group(&without_account.body);
    assert!(disabled.contains("disabled"), "{disabled}");
    assert!(
        disabled.contains("Tambahkan akun di Pengaturan"),
        "{disabled}"
    );
    let enabled = google_group(&with_account.body);
    assert!(enabled.contains("akun aktif: Pribadi"), "{enabled}");
    assert!(!enabled.contains("disabled"), "{enabled}");
    for option in [
        r#"value="google:gemini-3.1-flash-image@1K""#,
        r#"value="google:gemini-3.1-flash-image@0.5K""#,
        "Nano Banana 2 · hemat",
    ] {
        assert!(with_account.body.contains(option), "{option}");
    }

    app.shutdown().await;
}

#[tokio::test]
async fn the_image_picker_offers_seedream_under_runware_first_as_s8_03_draws_it() {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let master_key = config.master_key.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.unwrap())
        .with_master_key(master_key)
        .with_key_validator(StandInKeyValidator::new());
    let id = horror(&studio).await;

    let without_account = request(&app, "GET", &style_path(id), Some(&session), &[]).await;
    studio
        .add_provider_account(
            Provider::Runware,
            "Utama",
            "rw-test-0123456789abcdefrW9t",
            None,
        )
        .await
        .unwrap();
    let with_account = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    // S8-03 `u1dxVa`: the image select `cw3zX`, its menu `SJXr1`.
    let image_select = |html: &str| -> String {
        let start = html
            .find(r#"data-pencil-id="cw3zX""#)
            .unwrap_or_else(|| panic!("the image select cw3zX: {html}"));
        let menu = &html[start..];
        let end = menu.find("</select>").expect("the end of the select");
        menu[..end].to_owned()
    };
    let menu = image_select(&without_account.body);
    assert!(menu.contains(r#"data-pencil-id="SJXr1""#), "{menu}");
    let first_group = menu
        .split("<optgroup")
        .nth(1)
        .and_then(|group| group.split('>').next())
        .expect("a provider group");
    // The Runware group `iXQmQ` comes first; with no account it is shown
    // disabled, saying where to add one, and still holds the default.
    assert!(
        first_group.contains(r#"data-pencil-id="iXQmQ""#),
        "{first_group}"
    );
    assert!(first_group.contains("disabled"), "{first_group}");
    assert!(
        first_group.contains("Runware · Tambahkan akun di Pengaturan → API Keys"),
        "{first_group}"
    );
    let seedream = menu
        .split("<option")
        .find(|option| option.contains(r#"value="runware:bytedance:seedream@5.5""#))
        .expect("a Seedream 5.5 option");
    assert!(seedream.contains(r#"data-pencil-id="V8Qqn""#), "{seedream}");
    assert!(
        seedream.contains("selected"),
        "the new Niche's default: {seedream}"
    );
    assert!(
        seedream.contains("Seedream 5.5 · ≈$0.25/video"),
        "{seedream}"
    );
    let flash = menu
        .split("<option")
        .find(|option| option.contains(r#"value="runware:bytedance:seedream@5.0-flash""#))
        .expect("a Seedream 5.0 Flash option");
    assert!(flash.contains(r#"data-pencil-id="o5HcC""#), "{flash}");
    assert!(
        flash.contains("Seedream 5.0 Flash · hemat · ≈$0.19/video"),
        "{flash}"
    );
    assert!(
        without_account
            .body
            .contains("Still &amp; Character (≤10 referensi) dalam satu model · default"),
        "the default's note under the select"
    );

    let menu = image_select(&with_account.body);
    let first_group = menu
        .split("<optgroup")
        .nth(1)
        .and_then(|group| group.split('>').next())
        .unwrap();
    assert!(
        first_group.contains("Runware · akun aktif: Utama"),
        "{first_group}"
    );
    assert!(!first_group.contains("disabled"), "{first_group}");

    app.shutdown().await;
}

#[tokio::test]
async fn the_video_picker_offers_seedance_and_kling_under_runware_first() {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let master_key = config.master_key.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.unwrap())
        .with_master_key(master_key)
        .with_key_validator(StandInKeyValidator::new());
    let id = horror(&studio).await;
    studio
        .add_provider_account(
            Provider::Runware,
            "Utama",
            "rw-test-0123456789abcdefrW9t",
            None,
        )
        .await
        .unwrap();

    let page = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    // S8-03 `u1dxVa`: the video select `a14Ig`, its groups following the
    // image menu's pattern.
    let start = page
        .body
        .find(r#"data-pencil-id="a14Ig""#)
        .unwrap_or_else(|| panic!("the video select a14Ig: {}", page.body));
    let video_picker = &page.body[start..];
    let video_picker = &video_picker[..video_picker.find("</select>").unwrap()];
    assert!(
        video_picker.contains(r#"name="video_model""#),
        "{video_picker}"
    );
    let first_group = video_picker
        .split("<optgroup")
        .nth(1)
        .and_then(|group| group.split('>').next())
        .expect("a provider group");
    assert!(
        first_group.contains("Runware · akun aktif: Utama"),
        "Runware first: {first_group}"
    );
    let seedance = video_picker
        .split("<option")
        .find(|option| option.contains(r#"value="runware:bytedance:2@2""#))
        .expect("a Seedance option on Runware");
    assert!(
        seedance.contains("selected"),
        "the new Niche's default: {seedance}"
    );
    assert!(
        seedance.contains("Seedance 1.0 Pro Fast · 720p · ≈$0.10/klip 5 dtk"),
        "{seedance}"
    );
    assert!(
        video_picker.contains(r#"value="runware:klingai:6@0""#),
        "{video_picker}"
    );
    assert!(
        video_picker.contains("Kling 2.5 Turbo · ≈$0.21/klip 5 dtk"),
        "{video_picker}"
    );

    app.shutdown().await;
}

#[tokio::test]
async fn the_video_picker_offers_omni_flash_under_google_gemini() {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let master_key = config.master_key.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.unwrap())
        .with_master_key(master_key)
        .with_key_validator(StandInKeyValidator::new());
    let id = horror(&studio).await;
    studio
        .add_provider_account(
            Provider::Google,
            "Pribadi",
            "AIzaSyD-test-0123456789abcdefXk2Q",
            None,
        )
        .await
        .unwrap();

    let page = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    let video_picker = page
        .body
        .split(r#"name="video_model""#)
        .nth(1)
        .and_then(|rest| rest.split("</select>").next())
        .unwrap_or_else(|| panic!("a video picker: {}", page.body));
    assert!(
        video_picker.contains("Google Gemini · akun aktif: Pribadi"),
        "{video_picker}"
    );
    for option in [
        r#"value="google:gemini-omni-1.2-flash@360p""#,
        "Omni Flash 360p · ≈$0.12/klip 5 dtk",
        r#"value="google:gemini-omni-1.2-flash@720p""#,
        "Omni Flash 720p · ≈$0.35/klip 5 dtk",
    ] {
        assert!(video_picker.contains(option), "{option}: {video_picker}");
    }

    app.shutdown().await;
}

#[tokio::test]
async fn narrator_voices_are_listed_from_elevenlabs_with_a_preview() {
    let elevenlabs = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/voices"))
        .and(query_param_is_missing("next_page_token"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            include_str!("../../providers/tests/recorded/elevenlabs/voices_page1.json"),
            "application/json",
        ))
        .mount(&elevenlabs)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/voices"))
        .and(query_param("next_page_token", "cGFnZS0y"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            include_str!("../../providers/tests/recorded/elevenlabs/voices_page2.json"),
            "application/json",
        ))
        .mount(&elevenlabs)
        .await;
    let test_db = TestDb::create().await;
    let mut config = Config::for_tests(&test_db.url);
    config.provider_endpoints = ProviderEndpoints::all_at(&elevenlabs.uri());
    let master_key = config.master_key.clone();
    // Starting the app applies the migrations.
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let keys = Studio::new(db::connect(&test_db.url).await.unwrap())
        .with_master_key(master_key)
        .with_key_validator(StandInKeyValidator::new());
    keys.save_api_key(Provider::ElevenLabs, "sk_5e1f0c9a8b7d6e5f4a3b2c1d0e9f8a7b")
        .await
        .unwrap();
    let id = horror(&keys).await;

    let reply = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    let html = reply.body;
    assert!(html.contains("Adam"), "{html}");
    assert!(html.contains("Dominant, firm"));
    assert!(html.contains("Budi Narator"));
    assert!(
        !html.contains("Sarah"),
        "an English-only voice is not offered"
    );
    assert!(html.contains(r#"data-pencil-id="hE9BM""#));
    assert!(html.contains(
        "https://storage.googleapis.com/eleven-public-prod/premade/voices/pNInz6obpgDQGcFmaJgB/id-preview.mp3"
    ));
    app.shutdown().await;
}

#[tokio::test]
async fn saving_the_style_tab_reaches_studio() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    let library = Library::new();
    let mut style = json!({
        "visual_style": "documentary",
        "image_model": "fal:fal-ai/flux/dev",
        "narrator_voice": { "id": "Xb7hH8MSUJpSbSDYk0k2", "name": "Budi Narator" },
        "captions": false,
        "caption_style": "minimal",
        "music_folder": library.0.display().to_string(),
        "video_model": "fal:fal-ai/minimax/hailuo-02/standard/image-to-video",
        "quality_check": false,
        "quality_check_attempts": 2,
        "visual_source": "generated",
        "coded_look": preset_look(1),
    });

    let saved = save(&app, &session, id, &style).await;
    assert_eq!(saved.status, 200, "{saved:?}");
    let stored = studio.niche(id).await.unwrap().unwrap().style;
    assert_eq!(stored.visual_style, VisualStyle::Documentary);
    assert_eq!(stored.image_model, "fal:fal-ai/flux/dev");
    assert_eq!(
        stored.narrator_voice.map(|voice| voice.name).as_deref(),
        Some("Budi Narator")
    );
    assert!(!stored.captions);
    assert_eq!(stored.caption_style, CaptionStyle::Minimal);
    assert_eq!(stored.music_folder, Some(library.0.clone()));
    assert_eq!(
        stored.video_model.as_deref(),
        Some("fal:fal-ai/minimax/hailuo-02/standard/image-to-video")
    );
    assert_eq!(
        stored.quality_check,
        QualityCheckSettings {
            enabled: false,
            max_attempts: 2
        }
    );

    style["music_folder"] = json!("/tidak/ada/musik");
    let refused = save(&app, &session, id, &style).await;
    assert!(refused.body.contains("MusicFolder"), "{refused:?}");
    assert!(refused.body.contains("NotFound"), "{refused:?}");
    app.shutdown().await;
}

async fn save(
    app: &app::Running,
    session: &str,
    id: NicheId,
    style: &serde_json::Value,
) -> common::Reply {
    request_json(
        app,
        "/api/niche/style/save",
        session,
        &json!({ "id": id.get(), "style": style }),
    )
    .await
}

/// A preset's Look as the form carries it.
fn preset_look(index: usize) -> serde_json::Value {
    let look = coded_look::presets().remove(index).look;
    json!({
        "background": look.palette.background,
        "primary": look.palette.primary,
        "accent": look.palette.accent,
        "text": look.palette.text,
        "font": serde_json::to_value(look.font).unwrap(),
        "background_style": serde_json::to_value(look.background).unwrap(),
        "energy": serde_json::to_value(look.energy).unwrap(),
    })
}

/// The `<select` tags of `html` with this field name, if any.
fn has_select(html: &str, name: &str) -> bool {
    html.split("<select").any(|tag| {
        tag.split('>')
            .next()
            .is_some_and(|t| t.contains(&format!(r#"name="{name}""#)))
    })
}

#[tokio::test]
async fn a_generated_niche_offers_both_sources_and_its_model_pickers_but_no_coded_look() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;

    let reply = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    // S9-01 `dVV4A`: the choice between generated visuals and Coded (Claude).
    assert!(html.contains(r#"data-pencil-id="dVV4A""#), "{html}");
    assert!(html.contains("Sumber visual"));
    assert!(html.contains("Gambar &amp; video AI") || html.contains("Gambar & video AI"));
    assert!(html.contains("Coded (Claude)"));
    assert!(has_select(&html, "image_model"));
    assert!(has_select(&html, "video_model"));
    assert!(
        !html.contains(r#"data-pencil-id="FU0L5""#),
        "no Coded Look yet"
    );
    assert!(!html.contains("<iframe"));
    app.shutdown().await;
}

#[tokio::test]
async fn a_coded_niche_hides_its_model_pickers_and_shows_the_coded_look_with_a_sandboxed_sample() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    let look = coded_look::presets().remove(1);
    studio
        .edit_niche_style(
            id,
            NicheStyle {
                visual_source: VisualSource::Coded,
                coded_look: look.look.clone(),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();

    let reply = request(&app, "GET", &style_path(id), Some(&session), &[]).await;

    assert_eq!(reply.status, 200);
    let html = reply.body;
    assert!(!has_select(&html, "image_model"), "{html}");
    assert!(!has_select(&html, "video_model"), "{html}");
    assert!(
        !html.contains(r#"data-pencil-id="HDEvw""#),
        "no generated style card"
    );
    // The note: motion graphics, symbolic Characters.
    assert!(html.contains(r#"data-pencil-id="vrmCi""#), "{html}");
    assert!(html.contains("Coded Scene adalah motion graphics"));
    assert!(html.contains("tanpa lip-sync"));
    assert!(html.contains("tanpa Character Reference"));
    // S9-01 `FU0L5`: the presets (by name), the settings and the sample.
    assert!(html.contains(r#"data-pencil-id="FU0L5""#), "{html}");
    assert!(html.contains(r#"data-pencil-id="YmkeP""#));
    assert!(html.contains(r#"data-pencil-id="eT7kz""#));
    for preset in coded_look::presets() {
        assert!(html.contains(preset.name), "{}", preset.name);
    }
    for label in [
        "Gradien", "Grid", "Partikel", "Kabut", "Polos", "Tenang", "Sedang", "Dinamis",
    ] {
        assert!(html.contains(label), "{label}");
    }
    assert!(
        html.contains(&look.look.palette.primary),
        "the palette's hex"
    );
    // The live sample: the public Look sample route in a sandboxed frame.
    let frame = html
        .split("<iframe")
        .nth(1)
        .and_then(|rest| rest.split('>').next())
        .expect("a sample frame");
    assert!(frame.contains(r#"sandbox="allow-scripts""#), "{frame}");
    assert!(!frame.contains("allow-same-origin"), "{frame}");
    assert!(frame.contains("src=\"/look-sample?"), "{frame}");
    assert!(frame.contains("background=%23"), "{frame}");
    assert!(
        frame.contains(&format!("primary=%23{}", &look.look.palette.primary[1..])),
        "{frame}"
    );
    assert!(frame.contains("font=montserrat"), "{frame}");
    assert!(frame.contains("style=grid"), "{frame}");
    assert!(frame.contains("energy=dinamis"), "{frame}");
    app.shutdown().await;
}

#[tokio::test]
async fn a_coded_niche_with_free_voices_and_music_shows_zero_dollars_per_video() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    let library = Library::new();
    studio
        .edit_niche_style(
            id,
            NicheStyle {
                visual_source: VisualSource::Coded,
                narrator_voice: Some(NarratorVoice {
                    id: "azure:id-ID-ArdiNeural".into(),
                    name: "Ardi".into(),
                }),
                music_folder: Some(library.0.clone()),
                ..NicheStyle::default()
            },
        )
        .await
        .unwrap();
    studio
        .edit_music_settings(
            id,
            MusicSettings {
                source: MusicMode::Library,
                ..MusicSettings::default()
            },
        )
        .await
        .unwrap();

    let html = request(&app, "GET", &style_path(id), Some(&session), &[])
        .await
        .body;
    assert!(html.contains("$0 per video"), "{html}");

    // With generated music the estimate is no longer free.
    studio
        .edit_music_settings(
            id,
            MusicSettings {
                source: MusicMode::Generated,
                ..MusicSettings::default()
            },
        )
        .await
        .unwrap();
    let html = request(&app, "GET", &style_path(id), Some(&session), &[])
        .await
        .body;
    assert!(!html.contains("$0 per video"), "{html}");
    assert!(html.contains("$0.15 per video"), "{html}");
    app.shutdown().await;
}

#[tokio::test]
async fn saving_a_coded_niche_needs_no_image_model_and_keeps_the_look() {
    let test_db = TestDb::create().await;
    let app = start_serve(&test_db.url).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = studio(&test_db.url).await;
    let id = horror(&studio).await;
    let mut look = preset_look(2);
    look["primary"] = json!("#112233");
    let style = json!({
        "visual_style": "documentary",
        "image_model": "",
        "narrator_voice": null,
        "captions": true,
        "caption_style": "bold-pop",
        "music_folder": "",
        "video_model": "",
        "quality_check": true,
        "quality_check_attempts": 3,
        "visual_source": "coded",
        "coded_look": look,
    });

    let saved = save(&app, &session, id, &style).await;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert!(saved.body.contains("Saved"), "{saved:?}");
    let stored = studio.niche(id).await.unwrap().unwrap().style;
    assert_eq!(stored.visual_source, VisualSource::Coded);
    assert_eq!(stored.coded_look.palette.primary, "#112233");
    assert_eq!(stored.coded_look.font, coded_look::presets()[2].look.font);
    assert_eq!(
        stored.coded_look.energy,
        coded_look::presets()[2].look.energy
    );

    // A colour that is not #rrggbb is marked, and nothing is saved.
    let mut bad = style.clone();
    bad["coded_look"]["accent"] = json!("merah");
    let refused = save(&app, &session, id, &bad).await;
    assert!(refused.body.contains("CodedLook"), "{refused:?}");

    // Back to generated: the Look stays, the models are needed again.
    let mut back = style.clone();
    back["visual_source"] = json!("generated");
    let refused = save(&app, &session, id, &back).await;
    assert!(refused.body.contains("ImageModel"), "{refused:?}");
    back["image_model"] = json!("fal:fal-ai/flux/dev");
    let saved = save(&app, &session, id, &back).await;
    assert!(saved.body.contains("Saved"), "{saved:?}");
    let stored = studio.niche(id).await.unwrap().unwrap().style;
    assert_eq!(stored.visual_source, VisualSource::Generated);
    assert_eq!(stored.coded_look.palette.primary, "#112233");
    app.shutdown().await;
}
