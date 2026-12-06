//! Seam 1: Telegram notifications (US 87–90). With a chat linked, the
//! Operator gets a message when a Production waits at a Review Gate (Idea
//! and Story with answer buttons, Storyboard with a link to the web UI),
//! when a Final Video is ready, when a Production fails, and when the
//! month's spending reaches 80% and 100% of the limit; each event has its
//! own toggle, and Autopilot approvals come as one daily summary.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio, studio_with, work_to_storyboard_gate};
use providers::stand_in::{
    StandInImages, StandInMusic, StandInSpeech, StandInVideo, StandInWriter,
};
use providers::telegram::{Button, Chat, Message, StandInTelegram};
use providers::{Cost, ProviderError, Providers};
use studio::{
    ChatLink, Clock, GateMode, LINK_CODE_LIFETIME, NotificationToggles, ProductionId,
    ProductionStatus, SCHEDULE_OFFSET, StartProduction, StartResearch, Studio, TelegramAction,
    TelegramTestError, Usd,
};
use time::Time;

const WEB: &str = "https://studio.example.com";

fn operator() -> Chat {
    Chat {
        id: 51_234_567,
        private: true,
        name: "Rina Operator".into(),
    }
}

/// Studio with a stand-in Telegram, a linked chat, and the web UI's
/// address known.
async fn linked(mut harness: Harness) -> (Harness, StandInTelegram) {
    let telegram = StandInTelegram::new();
    harness.studio = harness
        .studio
        .clone()
        .with_telegram(Arc::new(telegram.clone()));
    let code = harness.studio.telegram_link_code().await.unwrap().code;
    assert_eq!(
        harness
            .studio
            .link_telegram_chat(&operator(), &code)
            .await
            .unwrap(),
        ChatLink::Linked
    );
    harness.studio.set_telegram_web_url(WEB).await.unwrap();
    (harness, telegram)
}

async fn start(studio: &Studio, idea: &str) -> ProductionId {
    let niche = short_niche(studio).await;
    studio
        .start_production(StartProduction {
            niche,
            idea: idea.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap()
}

fn titles(telegram: &StandInTelegram) -> Vec<String> {
    telegram
        .sent()
        .into_iter()
        .map(|sent| sent.message.title)
        .collect()
}

fn last(telegram: &StandInTelegram) -> Message {
    telegram.sent().pop().expect("a message was sent").message
}

fn action(label: &str, action: TelegramAction) -> Button {
    Button::Action {
        label: label.into(),
        data: action.data(),
    }
}

fn link(label: &str, path: &str) -> Button {
    Button::Link {
        label: label.into(),
        url: format!("{WEB}{path}"),
    }
}

#[tokio::test]
async fn a_story_waiting_at_the_story_gate_is_sent_with_approve_revise_and_reject_buttons() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    let id = start(studio, "Bus hantu jurusan Bekasi").await;
    studio.work_until_idle().await.unwrap();

    let sent = studio.deliver_notifications().await.unwrap();

    assert_eq!(sent, 1);
    let delivered = telegram.sent();
    assert_eq!(delivered[0].chat, operator().id);
    let message = &delivered[0].message;
    assert_eq!(message.title, "✋ Story Gate menunggu");
    assert_eq!(
        message.lines[0],
        "Horor Urban Legend · “Bus hantu jurusan Bekasi”"
    );
    assert!(message.lines.iter().any(|line| line.starts_with("Hook: “")));
    assert!(message.lines.iter().any(|line| line.contains(" Scene · ≈")));
    assert_eq!(
        message.buttons,
        vec![
            vec![
                action("✓ Setujui", TelegramAction::ApproveStory(id)),
                action("Minta revisi", TelegramAction::ReviseStory(id)),
            ],
            vec![
                action("Tolak", TelegramAction::RejectStory(id)),
                link("Buka di web ↗", &format!("/produksi/{}/story", id.get())),
            ],
        ]
    );
    // Sent once.
    assert_eq!(studio.deliver_notifications().await.unwrap(), 0);
}

#[tokio::test]
async fn ideas_waiting_at_the_idea_gate_can_each_be_chosen_researched_again_or_rejected() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio
        .start_research(StartResearch {
            niche,
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    let gate = studio.idea_gate(id).await.unwrap().unwrap();

    studio.deliver_notifications().await.unwrap();

    let message = last(&telegram);
    assert_eq!(message.title, "✋ Idea Gate menunggu");
    let choices: Vec<Button> = gate
        .ideas
        .iter()
        .enumerate()
        .map(|(n, idea)| {
            action(
                &format!("Pilih {}", n + 1),
                TelegramAction::ChooseIdea(id, idea.id),
            )
        })
        .collect();
    assert!(!choices.is_empty());
    assert_eq!(message.buttons[0], choices);
    assert_eq!(
        message.buttons[1],
        vec![
            action("Riset ulang", TelegramAction::ResearchAgain(id)),
            action("Tolak semua", TelegramAction::RejectIdeas(id)),
        ]
    );
    assert_eq!(
        message.buttons[2],
        vec![link(
            "Buka di web ↗",
            &format!("/produksi/{}/ide", id.get())
        )]
    );
    assert!(message.lines[1].starts_with(&format!("1. {}", gate.ideas[0].title)));
}

#[tokio::test]
async fn the_storyboard_gate_links_to_the_web_ui_and_the_final_video_to_its_download() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    let id = start(studio, "Rumah kosong di Menteng").await;
    studio.work_until_idle().await.unwrap();
    studio.deliver_notifications().await.unwrap();
    studio.approve_story(id).await.unwrap();
    work_to_storyboard_gate(studio, id).await;
    studio.deliver_notifications().await.unwrap();

    let storyboard = last(&telegram);
    assert_eq!(storyboard.title, "✋ Storyboard Gate menunggu");
    assert_eq!(
        storyboard.buttons,
        vec![vec![link(
            "Buka Storyboard di web ↗",
            &format!("/produksi/{}/storyboard", id.get())
        )]]
    );

    studio.approve_storyboard(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
    studio.deliver_notifications().await.unwrap();

    let done = last(&telegram);
    assert_eq!(done.title, "✅ Final Video siap");
    assert!(
        done.lines[1].starts_with("“Rumah kosong di Menteng” · 0:1"),
        "{:?}",
        done.lines
    );
    assert!(done.lines[1].contains("9:16"), "{:?}", done.lines);
    assert_eq!(
        done.buttons,
        vec![vec![
            link(
                "Unduh MP4",
                &format!("/media/produksi/{}/final.mp4", id.get())
            ),
            link("Publish Kit", &format!("/produksi/{}/final", id.get())),
        ]]
    );
    assert_eq!(
        titles(&telegram),
        [
            "✋ Story Gate menunggu",
            "✋ Storyboard Gate menunggu",
            "✅ Final Video siap"
        ]
    );
}

#[tokio::test]
async fn a_budget_decision_pause_is_sent_with_its_numbers_and_a_link_to_decide() {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(4));
    let providers = Providers {
        images: Arc::new(images),
        ..Providers::stand_ins()
    };
    let (harness, telegram) = linked(studio_with(providers).await).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Jembatan Ancol".into(),
            format: None,
            video_budget: Some(Usd::from_cents(10)),
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    work_to_storyboard_gate(studio, id).await;
    studio.deliver_notifications().await.unwrap();

    let message = last(&telegram);
    assert_eq!(message.title, "⚖️ Keputusan biaya menunggu");
    assert_eq!(
        message.lines[1],
        "Perkiraan $0.16 · Video Budget $0.10 · terpakai $0.16"
    );
    assert_eq!(
        message.buttons,
        vec![vec![link(
            "Putuskan di web ↗",
            &format!("/produksi/{}", id.get())
        )]]
    );
    assert!(
        !titles(&telegram).contains(&"✋ Storyboard Gate menunggu".to_owned()),
        "{:?}",
        titles(&telegram)
    );
}

#[tokio::test]
async fn a_failed_production_is_sent_with_its_step_and_a_retry_button() {
    let writer = StandInWriter::new();
    writer
        .script()
        .fail_next(1, ProviderError::fatal("401: invalid API key"));
    let providers = Providers {
        writer: Arc::new(writer),
        ..Providers::stand_ins()
    };
    let (harness, telegram) = linked(studio_with(providers).await).await;
    let studio = &harness.studio;
    let id = start(studio, "Gunung meletus, kenapa?").await;
    studio.work_until_idle().await.unwrap();

    studio.deliver_notifications().await.unwrap();

    let message = last(&telegram);
    assert_eq!(message.title, "⛔ Produksi gagal");
    assert_eq!(
        message.lines[1],
        "“Gunung meletus, kenapa?” · Story (401: invalid API key)"
    );
    assert_eq!(
        message.buttons,
        vec![vec![
            action("Coba lagi", TelegramAction::RetryProduction(id)),
            link("Buka di web ↗", &format!("/produksi/{}", id.get())),
        ]]
    );
}

#[tokio::test]
async fn nothing_is_sent_for_events_before_a_chat_is_linked() {
    let harness = studio().await;
    start(&harness.studio, "Bus hantu jurusan Bekasi").await;
    harness.studio.work_until_idle().await.unwrap();
    let (harness, telegram) = linked(harness).await;

    assert_eq!(harness.studio.deliver_notifications().await.unwrap(), 0);
    assert!(telegram.sent().is_empty());
}

#[tokio::test]
async fn an_event_whose_toggle_is_off_sends_nothing() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    studio
        .set_telegram_notifications(NotificationToggles {
            gate_waiting: false,
            ..NotificationToggles::default()
        })
        .await
        .unwrap();
    start(studio, "Bus hantu jurusan Bekasi").await;
    studio.work_until_idle().await.unwrap();

    assert_eq!(studio.deliver_notifications().await.unwrap(), 0);
    assert!(telegram.sent().is_empty());
    assert!(
        !studio
            .telegram_settings()
            .await
            .unwrap()
            .notifications
            .gate_waiting
    );
}

#[tokio::test]
async fn a_gate_answered_before_its_message_went_out_is_not_sent() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    let id = start(studio, "Bus hantu jurusan Bekasi").await;
    studio.work_until_idle().await.unwrap();
    studio.reject_story(id).await.unwrap();

    assert_eq!(studio.deliver_notifications().await.unwrap(), 0);
    assert!(telegram.sent().is_empty());
}

#[tokio::test]
async fn a_message_telegram_could_not_take_is_sent_again_later() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    telegram.fail_next_sends(1, ProviderError::retryable("Telegram sendMessage: 429"));
    start(studio, "Bus hantu jurusan Bekasi").await;
    studio.work_until_idle().await.unwrap();

    assert_eq!(studio.deliver_notifications().await.unwrap(), 0);
    assert_eq!(studio.deliver_notifications().await.unwrap(), 0);
    harness.clock.advance(time::Duration::minutes(1));
    assert_eq!(studio.deliver_notifications().await.unwrap(), 1);

    assert_eq!(titles(&telegram), ["✋ Story Gate menunggu"]);
}

/// Real providers (scripted stand-ins) whose writer charges 2¢ a call: a
/// Story step (the Story and its check) costs 4¢.
fn priced() -> Providers {
    let writer = StandInWriter::new();
    writer.script().charge(Cost::from_cents(2));
    Providers {
        writer: Arc::new(writer),
        speech: Arc::new(StandInSpeech::new()),
        azure_speech: Arc::new(StandInSpeech::azure()),
        images: Arc::new(StandInImages::new()),
        video: Arc::new(StandInVideo::new()),
        quality: Arc::new(providers::stand_in::StandInQuality::new()),
        music: Arc::new(StandInMusic::new()),
        sound_effects: Arc::new(providers::stand_in::StandInSoundEffects::new()),
        aligner: Arc::new(providers::stand_in::StandInAligner::new()),
        trends: Vec::new(),
    }
}

#[tokio::test]
async fn spending_sends_one_message_at_80_percent_and_one_at_the_limit() {
    let (harness, telegram) = linked(studio_with(priced()).await).await;
    let studio = &harness.studio;
    studio
        .set_telegram_notifications(NotificationToggles {
            gate_waiting: false,
            ..NotificationToggles::default()
        })
        .await
        .unwrap();
    studio
        .set_monthly_spending_limit(Usd::from_cents(5))
        .await
        .unwrap();

    start(studio, "Bus hantu jurusan Bekasi").await;
    studio.work_until_idle().await.unwrap();
    studio.deliver_notifications().await.unwrap();
    assert_eq!(titles(&telegram), ["⚠️ Pengeluaran bulan ini 80%"]);
    assert_eq!(
        last(&telegram).lines,
        ["$0.04 dari $0.05. Jadwal tetap berjalan sampai 100%."]
    );

    start(studio, "Kuntilanak di Jalan Tol").await;
    studio.work_until_idle().await.unwrap();
    studio.deliver_notifications().await.unwrap();
    studio.deliver_notifications().await.unwrap();

    assert_eq!(
        titles(&telegram),
        [
            "⚠️ Pengeluaran bulan ini 80%",
            "⛔ Monthly Spending Limit tercapai"
        ]
    );
}

#[tokio::test]
async fn autopilot_approvals_come_as_one_summary_after_the_evening_hour() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    studio
        .set_telegram_notifications(NotificationToggles {
            gate_waiting: false,
            autopilot_summary: true,
            ..NotificationToggles::default()
        })
        .await
        .unwrap();
    let niche = short_niche(studio).await;
    let mut gates = studio.niche(niche).await.unwrap().unwrap().review_gates;
    gates.story = GateMode::Autopilot;
    studio.edit_review_gates(niche, gates).await.unwrap();
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Bus hantu jurusan Bekasi".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    work_to_storyboard_gate(studio, id).await;
    // Passed on Autopilot, not sent one by one.
    studio.deliver_notifications().await.unwrap();
    let before_evening = telegram.sent().len();

    // The next evening hour (WIB) passes.
    let local = harness.clock.now().to_offset(SCHEDULE_OFFSET);
    let mut evening = local.replace_time(Time::from_hms(20, 0, 0).unwrap());
    if evening <= local {
        evening += time::Duration::DAY;
    }
    harness
        .clock
        .advance(evening - local + time::Duration::minutes(1));
    studio.deliver_notifications().await.unwrap();
    studio.deliver_notifications().await.unwrap();

    assert_eq!(before_evening, 0);
    let summary = last(&telegram);
    assert_eq!(summary.title, "🤖 Ringkasan Autopilot");
    assert_eq!(
        summary.lines,
        [
            "1 Review Gate disetujui otomatis sejak ringkasan terakhir:",
            "• “Bus hantu jurusan Bekasi” · Story Gate"
        ]
    );
    assert_eq!(telegram.sent().len(), 1);
}

#[tokio::test]
async fn only_a_private_chat_sending_the_current_link_code_is_linked() {
    let harness = studio().await;
    let studio = harness
        .studio
        .clone()
        .with_telegram(Arc::new(StandInTelegram::new()));
    let stranger = Chat {
        id: 99,
        private: true,
        name: "Orang Lain".into(),
    };
    let group = Chat {
        id: -100,
        private: false,
        name: "Grup Kreator".into(),
    };
    let link = studio.telegram_link_code().await.unwrap();
    assert!(link.code.len() >= 8, "{link:?}");
    assert_eq!(link.expires_at, harness.clock.now() + LINK_CODE_LIFETIME);
    assert_eq!(
        studio.telegram_link_code().await.unwrap(),
        link,
        "the same code until it expires"
    );

    // Without the code shown on the settings page, nobody gets in.
    for (chat, code) in [
        (&stranger, ""),
        (&stranger, "salah123"),
        (&group, link.code.as_str()),
    ] {
        assert_eq!(
            studio.link_telegram_chat(chat, code).await.unwrap(),
            ChatLink::Refused
        );
    }
    assert_eq!(studio.telegram_chat().await.unwrap(), None);
    assert_eq!(
        studio
            .link_telegram_chat(&operator(), &link.code)
            .await
            .unwrap(),
        ChatLink::Linked
    );
    assert_eq!(
        studio.link_telegram_chat(&operator(), "").await.unwrap(),
        ChatLink::AlreadyLinked
    );
    assert_eq!(
        studio
            .link_telegram_chat(&stranger, &link.code)
            .await
            .unwrap(),
        ChatLink::Refused,
        "a code links once"
    );
    let chat = studio.telegram_settings().await.unwrap().chat.unwrap();
    assert_eq!(
        (chat.id, chat.name.as_str()),
        (operator().id, "Rina Operator")
    );

    // After unlinking, a new code is needed, and it expires.
    studio.unlink_telegram_chat().await.unwrap();
    assert_eq!(studio.telegram_chat().await.unwrap(), None);
    let next = studio.telegram_link_code().await.unwrap();
    assert_ne!(next.code, link.code);
    harness
        .clock
        .advance(LINK_CODE_LIFETIME + time::Duration::SECOND);
    assert_eq!(
        studio
            .link_telegram_chat(&stranger, &next.code)
            .await
            .unwrap(),
        ChatLink::Refused,
        "an expired code"
    );
    let fresh = studio.telegram_link_code().await.unwrap();
    assert_ne!(fresh.code, next.code);
    assert_eq!(
        studio
            .link_telegram_chat(&stranger, &fresh.code)
            .await
            .unwrap(),
        ChatLink::Linked
    );
}

#[tokio::test]
async fn a_saved_bot_token_tells_who_the_bot_is() {
    let harness = studio().await;
    let studio = harness
        .studio
        .clone()
        .with_master_key(studio::MasterKey::generate())
        .with_key_validator(providers::keys::StandInKeyValidator::new())
        .with_telegram(Arc::new(StandInTelegram::new()));

    studio
        .save_api_key(
            studio::Provider::Telegram,
            "7123456789:AAHk3vQx-0123456789abcdef",
        )
        .await
        .unwrap();

    let settings = studio.telegram_settings().await.unwrap();
    assert_eq!(settings.bot_username.as_deref(), Some(StandInTelegram::BOT));
    assert!(matches!(settings.token, studio::ApiKeyState::Saved { .. }));
    // The API Keys tab does not list it.
    assert!(
        studio
            .api_keys()
            .await
            .unwrap()
            .iter()
            .all(|key| key.provider != studio::Provider::Telegram)
    );
}

#[tokio::test]
async fn a_test_message_goes_to_the_linked_chat() {
    let harness = studio().await;
    let telegram = StandInTelegram::new();
    let studio = harness.studio.with_telegram(Arc::new(telegram.clone()));

    assert!(matches!(
        studio.send_telegram_test().await,
        Err(TelegramTestError::NotLinked)
    ));
    let code = studio.telegram_link_code().await.unwrap().code;
    studio.link_telegram_chat(&operator(), &code).await.unwrap();
    studio.send_telegram_test().await.unwrap();

    assert_eq!(telegram.sent()[0].chat, operator().id);
}

#[test]
fn every_gate_action_survives_the_trip_through_telegram() {
    let id = ProductionId::from(4_200_000_123);
    let actions = [
        TelegramAction::ApproveStory(id),
        TelegramAction::RejectStory(id),
        TelegramAction::ReviseStory(id),
        TelegramAction::ChooseIdea(id, studio::IdeaId::from(9_000_000_001)),
        TelegramAction::ResearchAgain(id),
        TelegramAction::RejectIdeas(id),
        TelegramAction::RetryProduction(id),
    ];
    for action in actions {
        assert!(action.data().len() <= 64);
        assert_eq!(TelegramAction::parse(&action.data()), Some(action));
    }
    assert_eq!(TelegramAction::parse("sa:12:extra"), None);
    assert_eq!(TelegramAction::parse("zz:12"), None);
}

#[tokio::test]
async fn a_script_waiting_to_be_recorded_links_to_the_recording_gate() {
    let (harness, telegram) = linked(studio().await).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(studio::NarratorVoice {
        id: "operator".into(),
        name: "Suara saya".into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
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

    studio.deliver_notifications().await.unwrap();

    let message = last(&telegram);
    assert_eq!(message.title, "🎙️ Naskah siap direkam");
    assert_eq!(
        message.buttons,
        vec![vec![link(
            "Buka Recording Gate ↗",
            &format!("/produksi/{}/rekaman", id.get())
        )]]
    );
}
