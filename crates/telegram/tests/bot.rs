//! The Telegram bot as a thin caller of Studio (US 88): `/start <code>`
//! links the Operator's chat, and the buttons under Idea and Story Gate notifications
//! answer the gate, a revision taking its feedback from the next message.
//! Only the linked chat is answered. Studio runs on a throwaway Postgres
//! with stand-in providers; Telegram is a stand-in.

use std::sync::Arc;
use std::time::Duration;

use db::testing::TestDb;
use providers::telegram::{Chat, StandInTelegram, UpdateEvent};
use studio::{
    IdeaGateState, ManualClock, NicheId, NicheSettings, NicheStyle, ProductionId, ProductionStatus,
    StartProduction, StartResearch, Step, StoryGateState, Studio, TelegramAction, VisualSource,
};
use telegram::Bot;

struct Harness {
    studio: Studio,
    telegram: StandInTelegram,
    bot: Bot,
    pool: db::PgPool,
    offset: Option<i64>,
    _db: TestDb,
}

impl Harness {
    async fn new() -> Self {
        let (db, pool) = TestDb::migrated().await;
        let telegram = StandInTelegram::new();
        let studio = Studio::new(pool.clone())
            .with_clock(ManualClock::starting_now())
            .with_providers(providers::Providers::stand_ins())
            .with_telegram(Arc::new(telegram.clone()));
        let bot = Bot::new(studio.clone());
        Self {
            studio,
            telegram,
            bot,
            pool,
            offset: None,
            _db: db,
        }
    }

    /// The Operator's chat, linked.
    async fn linked() -> Self {
        let mut harness = Self::new().await;
        let code = harness.studio.telegram_link_code().await.unwrap().code;
        harness.text(&operator(), &format!("/start {code}")).await;
        harness
    }

    async fn text(&mut self, chat: &Chat, text: &str) {
        self.telegram.push(UpdateEvent::Text {
            chat: chat.clone(),
            text: text.into(),
        });
        self.poll().await;
    }

    async fn press(&mut self, chat: &Chat, action: TelegramAction) {
        self.telegram.push(UpdateEvent::ButtonPressed {
            callback: "cb-1".into(),
            chat: chat.clone(),
            message: 77,
            data: action.data(),
        });
        self.poll().await;
    }

    async fn poll(&mut self) {
        self.bot
            .poll(&mut self.offset, Duration::ZERO)
            .await
            .expect("updates are fetched");
    }

    fn replies(&self) -> Vec<String> {
        self.telegram
            .sent()
            .into_iter()
            .map(|sent| sent.message.title)
            .collect()
    }

    async fn niche(&self) -> NicheId {
        self.studio
            .create_niche(NicheSettings {
                name: "Horor Urban Legend".into(),
                content_direction: "Kisah horor dan urban legend Indonesia.".into(),
                ..NicheSettings::default()
            })
            .await
            .unwrap()
    }

    /// A Production waiting at the Story Gate.
    async fn at_story_gate(&self) -> ProductionId {
        let niche = self.niche().await;
        let id = self
            .studio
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
        self.studio.work_until_idle().await.unwrap();
        id
    }

    /// A Production waiting at the Idea Gate.
    async fn at_idea_gate(&self) -> ProductionId {
        let niche = self.niche().await;
        let id = self
            .studio
            .start_research(StartResearch {
                niche,
                format: None,
                video_budget: None,
                dry_run: false,
                narrator_voice: None,
            })
            .await
            .unwrap();
        self.studio.work_until_idle().await.unwrap();
        id
    }

    /// A coded Production waiting at the Coded Scenes Gate (set up in the
    /// database: reaching it for real renders in Chromium, which the Studio
    /// tests do).
    async fn at_coded_scenes_gate(&self) -> ProductionId {
        let niche = self.niche().await;
        self.studio
            .edit_niche_style(
                niche,
                NicheStyle {
                    visual_source: VisualSource::Coded,
                    ..NicheStyle::default()
                },
            )
            .await
            .unwrap();
        let id = self
            .studio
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
        sqlx::query("UPDATE productions SET status = 'waiting', step = 'visuals' WHERE id = $1")
            .bind(id.get())
            .execute(&self.pool)
            .await
            .unwrap();
        id
    }

    async fn story_state(&self, id: ProductionId) -> StoryGateState {
        self.studio.story_review(id).await.unwrap().unwrap().state
    }
}

fn operator() -> Chat {
    Chat {
        id: 51_234_567,
        private: true,
        name: "Rina Operator".into(),
    }
}

fn stranger() -> Chat {
    Chat {
        id: 99_887_766,
        private: true,
        name: "Orang Lain".into(),
    }
}

#[tokio::test]
async fn start_with_the_link_code_links_the_operators_chat_and_the_bot_ignores_every_other_chat() {
    let mut harness = Harness::new().await;
    let code = harness.studio.telegram_link_code().await.unwrap().code;

    // A stranger who finds the bot first cannot link without the code.
    harness.text(&stranger(), "/start").await;
    harness.text(&stranger(), "/start tebak123").await;
    assert_eq!(harness.studio.telegram_chat().await.unwrap(), None);
    harness.text(&operator(), &format!("/start {code}")).await;
    harness.text(&stranger(), &format!("/start {code}")).await;
    harness.text(&stranger(), "halo bot").await;

    assert_eq!(
        harness.studio.telegram_chat().await.unwrap(),
        Some(operator().id)
    );
    let sent = harness.telegram.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].chat, operator().id);
    assert_eq!(sent[0].message.title, "✅ Terhubung dengan AI Video Studio");
}

#[tokio::test]
async fn approve_passes_the_story_gate_and_retires_the_buttons() {
    let mut harness = Harness::linked().await;
    let id = harness.at_story_gate().await;

    harness
        .press(&operator(), TelegramAction::ApproveStory(id))
        .await;

    assert_eq!(harness.story_state(id).await, StoryGateState::Approved);
    assert_eq!(harness.telegram.answers(), ["Story disetujui"]);
    assert_eq!(harness.telegram.removed_buttons(), [(operator().id, 77)]);
    assert_eq!(harness.replies().last().unwrap(), "✓ Story disetujui");
}

#[tokio::test]
async fn revise_takes_its_feedback_from_the_next_message() {
    let mut harness = Harness::linked().await;
    let id = harness.at_story_gate().await;

    harness
        .press(&operator(), TelegramAction::ReviseStory(id))
        .await;
    assert_eq!(harness.story_state(id).await, StoryGateState::Waiting);
    assert_eq!(
        harness.replies().last().unwrap(),
        "Kirim feedback revisi untuk Story ini:"
    );

    harness
        .text(
            &operator(),
            "Twist-nya terlalu cepat. Taruh di Scene terakhir saja.",
        )
        .await;

    assert_eq!(
        harness.story_state(id).await,
        StoryGateState::Revising {
            revision: 1,
            feedback: "Twist-nya terlalu cepat. Taruh di Scene terakhir saja.".into()
        }
    );
    assert_eq!(harness.replies().last().unwrap(), "✍️ Revisi #1 berjalan…");
}

#[tokio::test]
async fn a_revision_can_be_withdrawn_before_its_feedback() {
    let mut harness = Harness::linked().await;
    let id = harness.at_story_gate().await;

    harness
        .press(&operator(), TelegramAction::ReviseStory(id))
        .await;
    harness.text(&operator(), "/batal").await;
    harness.text(&operator(), "ini bukan feedback").await;

    assert_eq!(harness.story_state(id).await, StoryGateState::Waiting);
}

#[tokio::test]
async fn reject_ends_the_production_at_the_story_gate() {
    let mut harness = Harness::linked().await;
    let id = harness.at_story_gate().await;

    harness
        .press(&operator(), TelegramAction::RejectStory(id))
        .await;

    let production = harness.studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Rejected);
}

#[tokio::test]
async fn a_button_pressed_in_another_chat_does_nothing() {
    let mut harness = Harness::linked().await;
    let id = harness.at_story_gate().await;

    harness
        .press(&stranger(), TelegramAction::ApproveStory(id))
        .await;

    assert_eq!(harness.story_state(id).await, StoryGateState::Waiting);
    assert!(harness.telegram.answers().is_empty());
}

#[tokio::test]
async fn a_gate_answered_on_the_web_meanwhile_is_reported_as_answered() {
    let mut harness = Harness::linked().await;
    let id = harness.at_story_gate().await;
    harness.studio.approve_story(id).await.unwrap();

    harness
        .press(&operator(), TelegramAction::RejectStory(id))
        .await;

    assert_eq!(harness.story_state(id).await, StoryGateState::Approved);
    assert_eq!(
        harness.telegram.answers(),
        ["Story Gate ini sudah dijawab."]
    );
}

#[tokio::test]
async fn choose_picks_an_idea_at_the_idea_gate() {
    let mut harness = Harness::linked().await;
    let id = harness.at_idea_gate().await;
    let gate = harness.studio.idea_gate(id).await.unwrap().unwrap();
    let pick = gate.ideas.last().unwrap();

    harness
        .press(&operator(), TelegramAction::ChooseIdea(id, pick.id))
        .await;

    let gate = harness.studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Chosen);
    assert!(
        gate.ideas
            .iter()
            .any(|idea| idea.id == pick.id && idea.chosen)
    );
    assert_eq!(
        harness.studio.production(id).await.unwrap().unwrap().step,
        Step::Story
    );
}

#[tokio::test]
async fn research_again_takes_its_guidance_from_the_next_message() {
    let mut harness = Harness::linked().await;
    let id = harness.at_idea_gate().await;

    harness
        .press(&operator(), TelegramAction::ResearchAgain(id))
        .await;
    harness.text(&operator(), "Fokus ke kisah Jawa Timur").await;

    let gate = harness.studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.round, 2);
    assert_eq!(gate.guidance.as_deref(), Some("Fokus ke kisah Jawa Timur"));
    assert_eq!(
        harness.replies().last().unwrap(),
        "🔎 Riset ulang berjalan…"
    );
}

#[tokio::test]
async fn reject_all_ends_the_production_at_the_idea_gate() {
    let mut harness = Harness::linked().await;
    let id = harness.at_idea_gate().await;

    harness
        .press(&operator(), TelegramAction::RejectIdeas(id))
        .await;

    let gate = harness.studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Rejected);
}

#[tokio::test]
async fn setujui_semua_passes_the_coded_scenes_gate_and_retires_the_buttons() {
    let mut harness = Harness::linked().await;
    let id = harness.at_coded_scenes_gate().await;

    harness
        .press(&operator(), TelegramAction::ApproveCodedScenes(id))
        .await;

    let production = harness.studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Render, "{production:?}");
    assert_ne!(production.status, ProductionStatus::Waiting);
    assert_eq!(harness.telegram.answers(), ["Coded Scenes disetujui"]);
    assert_eq!(harness.telegram.removed_buttons(), [(operator().id, 77)]);
    assert_eq!(
        harness.replies().last().unwrap(),
        "✅ Coded Scenes disetujui"
    );

    // Pressing it again (or after the web answered) only says so.
    harness
        .press(&operator(), TelegramAction::ApproveCodedScenes(id))
        .await;
    assert_eq!(
        harness.telegram.answers().last().unwrap(),
        "Coded Scenes Gate ini sudah dijawab."
    );
    assert_eq!(harness.replies().len(), 2, "linked + approved, no more");
}
