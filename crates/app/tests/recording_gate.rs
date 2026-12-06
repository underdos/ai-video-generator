//! The Recording Gate screens (S6-05 `eYbyw`, S6-06 `rKhAN`) and the take
//! upload route reach Studio. The gate's behaviour itself is tested at the
//! Studio seam.

mod common;

use app::Config;
use common::{request, signed_in_cookie, start_serve_with};
use db::testing::TestDb;
use studio::{
    AssetStore, NarratorVoice, NicheSettings, ProductionId, ProductionStatus, StartProduction,
    Step, Studio, VoiceId,
};

struct Gate {
    app: app::Running,
    studio: Studio,
    id: ProductionId,
    session: String,
    _files: DataDir,
    _db: TestDb,
}

/// The app's data directory, removed on drop.
struct DataDir(std::path::PathBuf);

impl Drop for DataDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A Dry Run narrated by the Operator, waiting at its Recording Gate, and
/// the app sharing its database and files.
async fn at_recording_gate() -> Gate {
    let test_db = TestDb::create().await;
    let config = Config::for_tests(&test_db.url);
    let data_dir = config.data_dir.clone();
    let app = start_serve_with(config).await;
    let session = signed_in_cookie(&test_db.url).await;
    let studio = Studio::new(db::connect(&test_db.url).await.expect("connect"))
        .with_assets(AssetStore::new(data_dir.clone()));
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    let niche = studio.create_niche(settings).await.unwrap();
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(NarratorVoice {
        id: VoiceId::operator().to_string(),
        name: "Suara saya".into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
    let id = studio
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
    studio.work_until_idle().await.unwrap();
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Recording)
    );
    Gate {
        app,
        studio,
        id,
        session,
        _files: DataDir(data_dir),
        _db: test_db,
    }
}

/// 0.8 s of a 16 kHz mono tone as WAV.
fn wav() -> Vec<u8> {
    let samples: u32 = 12_800;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    for field in [16_u32.to_le_bytes(), [1, 0, 1, 0], 16_000_u32.to_le_bytes()] {
        bytes.extend_from_slice(&field);
    }
    bytes.extend_from_slice(&32_000_u32.to_le_bytes());
    bytes.extend_from_slice(&[2, 0, 16, 0]);
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(samples * 2).to_le_bytes());
    // A 220 Hz tone: a silent take would be refused.
    for n in 0..samples {
        let phase = f64::from(n) * 220.0 * std::f64::consts::TAU / 16_000.0;
        let sample = (phase.sin() * 6_000.0) as i16;
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

/// POSTs `file` as the multipart field `file` to `path`.
async fn upload(t: &Gate, path: &str, name: &str, file: &[u8]) -> (u16, serde_json::Value) {
    let mut body = format!(
        "--XyZ\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n--XyZ--\r\n");
    let addr = t.app.http_addr().unwrap();
    let reply = reqwest::Client::new()
        .post(format!("http://{addr}{path}"))
        .header("cookie", &t.session)
        .header("content-type", "multipart/form-data; boundary=XyZ")
        .body(body)
        .send()
        .await
        .unwrap();
    let status = reply.status().as_u16();
    (status, reply.json().await.unwrap_or_default())
}

#[tokio::test]
async fn the_recording_gate_lists_the_lines_and_the_teleprompter_shows_one() {
    let t = at_recording_gate().await;
    let gate = t.studio.recording_gate(t.id).await.unwrap().unwrap();
    let first = &gate.lines[0];

    let list = request(
        &t.app,
        "GET",
        &format!("/produksi/{}/rekaman", t.id.get()),
        Some(&t.session),
        &[],
    )
    .await;
    let prompter = request(
        &t.app,
        "GET",
        &format!("/produksi/{}/rekaman/{}", t.id.get(), first.number),
        Some(&t.session),
        &[],
    )
    .await;

    assert_eq!(list.status, 200);
    assert!(
        list.body.contains(r#"data-pencil-id="eYbyw""#),
        "{}",
        list.body
    );
    assert_eq!(
        list.body.matches(r#"data-pencil-id="V5LlFQ""#).count(),
        gate.lines.len()
    );
    assert!(list.body.contains("Lanjut ke Suara"));
    assert_eq!(prompter.status, 200);
    assert!(prompter.body.contains(r#"data-pencil-id="rKhAN""#));
    assert!(prompter.body.contains(&first.text));
    assert!(
        prompter
            .body
            .contains(&format!("Line 1 dari {}", gate.lines.len()))
    );
    assert!(prompter.body.contains(&first.visual_description));
    t.app.shutdown().await;
}

#[tokio::test]
async fn an_uploaded_take_becomes_the_lines_voice() {
    let t = at_recording_gate().await;
    let line = t.studio.recording_gate(t.id).await.unwrap().unwrap().lines[0].id;
    let path = format!("/media/rekaman/{}/{}", t.id.get(), line.get());

    let (status, outcome) = upload(&t, &path, "take.wav", &wav()).await;
    let (_, refused) = upload(&t, &path, "notes.txt", b"bukan audio").await;

    assert_eq!(status, 200);
    assert_eq!(outcome["Recorded"]["takes"], 1, "{outcome}");
    // A Dry Run aligns with the stand-in, so the timing is not estimated.
    assert_eq!(outcome["Recorded"]["timing_estimated"], false, "{outcome}");
    assert_eq!(refused, "Unsupported");
    let take = t.studio.recording_gate(t.id).await.unwrap().unwrap().lines[0]
        .take
        .clone()
        .expect("the take is stored");
    assert!((700..=900).contains(&take.duration_ms), "{take:?}");
    let served = request(
        &t.app,
        "GET",
        &format!("/media/produksi/{}/{}", t.id.get(), take.key),
        Some(&t.session),
        &[],
    )
    .await;
    assert_eq!(served.status, 200);
    t.app.shutdown().await;
}
