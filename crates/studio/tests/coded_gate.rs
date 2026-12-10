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

#[tokio::test]
async fn telegram_tells_the_operator_a_coded_production_waits_with_a_link_to_the_gate() {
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
    let niche = coded_niche(studio).await;
    let id = studio.start_production(dry_run(niche)).await.unwrap();

    work_through_gates_until(studio, id, Some(Step::Visuals)).await;
    studio.deliver_notifications().await.unwrap();

    let message = telegram.sent().pop().expect("a message was sent").message;
    assert_eq!(message.title, "🎬 Coded Scenes Gate menunggu");
    assert!(message.lines[0].contains("Coded Scene"), "{message:?}");
    assert_eq!(message.buttons.len(), 1, "{message:?}");
    assert_eq!(
        message.buttons[0],
        vec![Button::Link {
            label: "Putar Scene di web ↗".into(),
            url: format!("https://studio.example.com/produksi/{}/coded", id.get()),
        }]
    );
}
