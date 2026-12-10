//! Seam 1: the Coded Scenes gate (spec #75, ticket #81). After Visuals a
//! coded Production waits for the Operator to play every Coded Scene and
//! approve the set; the Render step comes next. Autopilot passes the gate,
//! and a generated Niche never stops at it.

mod common;

use std::sync::Arc;

use common::{short_niche, studio, work_through_gates, work_through_gates_until};
use providers::telegram::{Button, Chat, StandInTelegram};
use studio::{
    ChatLink, CodedScenesGateError, GateMode, NicheId, NicheStyle, ProductionId, ProductionStatus,
    ReviewGateSettings, StartProduction, Step, StepState, Studio, VisualSource,
};
use studio::{Clock, TelegramAction};

fn dry_run(niche: NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.".into(),
        format: None,
        video_budget: None,
        dry_run: true,
        narrator_voice: None,
    }
}

async fn coded_niche(studio: &Studio) -> NicheId {
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");
    niche
}

async fn activity(studio: &Studio, id: ProductionId) -> Vec<String> {
    studio
        .production_activity(id)
        .await
        .unwrap()
        .into_iter()
        .map(|entry| entry.message)
        .collect()
}

#[tokio::test]
async fn a_coded_production_waits_after_visuals_and_approve_all_moves_it_to_render() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio.start_production(dry_run(niche)).await.unwrap();

    work_through_gates_until(studio, id, Some(Step::Visuals)).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(
        production.status,
        ProductionStatus::Waiting,
        "{production:?}"
    );
    assert_eq!(production.step, Step::Visuals);
    let visuals = production
        .steps
        .iter()
        .find(|step| step.step == Step::Visuals)
        .unwrap();
    assert_eq!(visuals.state, StepState::Waiting);
    assert!(
        activity(studio, id)
            .await
            .iter()
            .any(|message| message.contains("Menunggu review di Coded Scenes Gate")),
        "{:?}",
        activity(studio, id).await
    );

    let gate = studio
        .coded_scenes_gate(id)
        .await
        .unwrap()
        .expect("a coded Production has the gate");
    assert!(gate.at_gate);
    assert!(!gate.scenes.is_empty());
    for (index, scene) in gate.scenes.iter().enumerate() {
        assert_eq!(scene.number as usize, index + 1);
        assert!(!scene.title_card, "a Dry Run has no Title Card");
        assert!(scene.ready, "Scene {} is ready to play", scene.number);
        assert!(scene.audio.is_some(), "its voices come along");
        assert!(scene.duration.as_millis() > 0);
        // The Scene plays from a signed URL that needs no session.
        let path = studio.scene_preview_path(id, scene.id);
        assert!(
            path.starts_with(&format!("/coded/{}/{}/", id.get(), scene.id.get()))
                && path.ends_with("/scene.html"),
            "{path}"
        );
    }

    studio.approve_coded_scenes(id).await.expect("approved");
    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.step, Step::Render, "{production:?}");
    assert_ne!(production.status, ProductionStatus::Waiting);
    let visuals = production
        .steps
        .iter()
        .find(|step| step.step == Step::Visuals)
        .unwrap();
    assert_eq!(visuals.state, StepState::Done);
    assert!(
        activity(studio, id)
            .await
            .iter()
            .any(|message| message.contains("Coded Scenes disetujui")),
    );
    assert!(
        matches!(
            studio.approve_coded_scenes(id).await,
            Err(CodedScenesGateError::NotAtGate)
        ),
        "the gate is answered once"
    );
}

#[tokio::test]
async fn autopilot_passes_the_coded_scenes_gate() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    studio
        .edit_review_gates(
            niche,
            ReviewGateSettings {
                coded_scenes: GateMode::Autopilot,
                ..ReviewGateSettings::default()
            },
        )
        .await
        .unwrap();
    let id = studio.start_production(dry_run(niche)).await.unwrap();

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let log = activity(studio, id).await;
    assert!(
        log.iter()
            .any(|message| message.contains("Coded Scenes Gate lolos otomatis (Autopilot)")),
        "{log:?}"
    );
    assert!(
        !log.iter()
            .any(|message| message.contains("Menunggu review di Coded Scenes Gate")),
        "{log:?}"
    );
}

#[tokio::test]
async fn a_generated_niche_never_stops_at_the_coded_scenes_gate() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    // Manual is the default: a generated Niche must not even look at it.
    let id = studio.start_production(dry_run(niche)).await.unwrap();

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().expect("exists");
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert!(studio.coded_scenes_gate(id).await.unwrap().is_none());
    assert!(
        !activity(studio, id)
            .await
            .iter()
            .any(|message| message.contains("Coded Scenes")),
    );
}

#[tokio::test]
async fn the_coded_scenes_gate_mode_is_saved_with_the_niche() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let saved = studio.niche(niche).await.unwrap().unwrap().review_gates;
    assert_eq!(saved.coded_scenes, GateMode::Manual);

    studio
        .edit_review_gates(
            niche,
            ReviewGateSettings {
                coded_scenes: GateMode::Autopilot,
                ..saved
            },
        )
        .await
        .unwrap();
    let saved = studio.niche(niche).await.unwrap().unwrap().review_gates;
    assert_eq!(saved.coded_scenes, GateMode::Autopilot);
    assert_eq!(
        saved.mode(studio::Gate::CodedScenes),
        GateMode::Autopilot,
        "the gate reads it"
    );
}

/// A Studio wired to a stand-in Telegram, with the Operator's chat linked
/// and the web address known.
async fn with_telegram() -> (common::Harness, StandInTelegram) {
    let mut harness = studio().await;
    let telegram = StandInTelegram::new();
    harness.studio = harness
        .studio
        .clone()
        .with_telegram(Arc::new(telegram.clone()));
    let studio = &harness.studio;
    let chat = Chat {
        id: 51_234_567,
        private: true,
        name: "Rina Operator".into(),
    };
    let code = studio.telegram_link_code().await.unwrap().code;
    assert_eq!(
        studio.link_telegram_chat(&chat, &code).await.unwrap(),
        ChatLink::Linked
    );
    studio
        .set_telegram_web_url("https://studio.example.com")
        .await
        .unwrap();
    (harness, telegram)
}

#[tokio::test]
async fn telegram_sends_a_480p_preview_per_scene_then_the_message_with_both_buttons() {
    let (harness, telegram) = with_telegram().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio.start_production(dry_run(niche)).await.unwrap();

    work_through_gates_until(studio, id, Some(Step::Visuals)).await;
    studio.deliver_notifications().await.unwrap();

    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    let videos = telegram.sent_videos();
    assert_eq!(videos.len(), gate.scenes.len(), "one sendVideo per Scene");
    for (video, scene) in videos.iter().zip(&gate.scenes) {
        assert!(
            video
                .video
                .caption
                .starts_with(&format!("S{} · ", scene.number)),
            "{:?}",
            video.video.caption
        );
        assert!(
            video.video.caption.ends_with(" · 480p"),
            "{:?}",
            video.video
        );
        assert_eq!(
            video.video.width.min(video.video.height),
            480,
            "a 480p preview"
        );
        assert!(
            video
                .video
                .path
                .ends_with(format!("coded/scene-{}.preview.mp4", scene.id.get()))
        );
        assert!(
            video.video.path.is_file(),
            "the preview is uploaded from disk"
        );
        assert!(video.video.duration_secs > 0);
    }
    let messages = telegram.sent();
    let message = messages.last().expect("the gate message follows");
    assert!(
        videos.iter().all(|video| video.id < message.id),
        "the previews come first"
    );
    assert_eq!(message.message.title, "🎬 Coded Scenes menunggu");
    assert_eq!(
        message.message.buttons,
        vec![vec![
            Button::Action {
                label: "✓ Setujui semua".into(),
                data: TelegramAction::ApproveCodedScenes(id).data(),
            },
            Button::Link {
                label: "Revisi di web ↗".into(),
                url: format!("https://studio.example.com/produksi/{}/coded", id.get()),
            },
        ]],
        "{:?}",
        message.message
    );
    assert!(
        message
            .message
            .lines
            .iter()
            .any(|line| line.contains("Revisi per Scene hanya bisa di web")),
        "{:?}",
        message.message
    );

    // A preview over Telegram's size limit goes as a link to the gate page.
    telegram.set_video_limit(1);
    sqlx::query(
        "INSERT INTO telegram_notifications (kind, production_id, detail, created_at, due_at) \
         VALUES ('gate', $1, 'visuals', $2, $2)",
    )
    .bind(id.get())
    .bind(harness.clock.now())
    .execute(&harness.pool)
    .await
    .unwrap();
    studio.deliver_notifications().await.unwrap();

    assert_eq!(
        telegram.sent_videos().len(),
        gate.scenes.len(),
        "no more uploads"
    );
    let after: Vec<_> = telegram.sent().into_iter().skip(messages.len()).collect();
    assert_eq!(after.len(), gate.scenes.len() + 1, "{after:?}");
    for (sent, scene) in after.iter().zip(&gate.scenes) {
        assert!(
            sent.message
                .title
                .starts_with(&format!("S{} · ", scene.number)),
            "{:?}",
            sent.message
        );
        assert!(
            sent.message.lines[0].contains("melebihi batas video Telegram"),
            "{:?}",
            sent.message
        );
        assert_eq!(
            sent.message.buttons,
            vec![vec![Button::Link {
                label: format!("Putar S{} di web ↗", scene.number),
                url: format!("https://studio.example.com/produksi/{}/coded", id.get()),
            }]]
        );
    }
    assert_eq!(
        after.last().unwrap().message.title,
        "🎬 Coded Scenes menunggu"
    );
}

#[tokio::test]
async fn telegram_warns_when_autopilot_passes_a_gate_with_a_title_card() {
    let (harness, telegram) = with_telegram().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    studio
        .edit_review_gates(
            niche,
            ReviewGateSettings {
                coded_scenes: GateMode::Autopilot,
                ..ReviewGateSettings::default()
            },
        )
        .await
        .unwrap();
    let id = studio.start_production(dry_run(niche)).await.unwrap();

    work_through_gates(studio, id).await;
    // The message is built when it goes out: flag Scene 2 as a Title Card.
    sqlx::query("UPDATE scenes SET title_card = true WHERE production_id = $1 AND position = 1")
        .bind(id.get())
        .execute(&harness.pool)
        .await
        .unwrap();
    studio.deliver_notifications().await.unwrap();

    let sent = telegram.sent();
    let warning = sent
        .iter()
        .find(|sent| sent.message.title == "⚡ Autopilot menyetujui Coded Scenes")
        .unwrap_or_else(|| panic!("{sent:?}"));
    let text = warning.message.text();
    assert!(text.contains("S2 jadi Title Card"), "{text}");
    assert_eq!(
        warning.message.buttons,
        vec![vec![Button::Link {
            label: "Lihat S2 di web ↗".into(),
            url: format!("https://studio.example.com/produksi/{}/coded", id.get()),
        }]]
    );
    assert!(
        telegram.sent_videos().is_empty(),
        "nothing waits to be played"
    );
}
