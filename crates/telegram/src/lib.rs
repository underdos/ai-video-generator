//! Telegram bot: notifications and Idea/Story/Coded Scenes Review Gate
//! actions (US 87–90, US 37).
//!
//! Calls Studio only. [`run`] is the `serve` role's part: it long-polls the
//! bot's updates while a bot token is saved and hands each to
//! [`Bot::handle`], and it asks Studio to deliver due notifications every
//! few seconds.
//!
//! The bot answers only the linked chat (the private chat that sent
//! `/start <code>` with the code shown on the settings page). A button under a notification runs its Studio command; asking
//! for a Story revision or researching Ideas again first asks for feedback,
//! which the next chat message gives.

use std::time::Duration;

use studio::{
    ChatLink, CodedScenesGateError, FeedbackRequest, Gate, IdeaGateError, IdeaGateState,
    ProductionId, Provider, ProviderError, RetryProductionError, StoryGateError, StoryGateState,
    Studio, TelegramAction, TelegramChat as Chat, TelegramEvent as UpdateEvent,
    TelegramMessage as Message, TelegramUpdate as Update,
};
use tokio::sync::watch;

/// How long one long poll waits for an update.
pub const POLL_WAIT: Duration = Duration::from_secs(25);

/// How often due notifications are delivered.
pub const DELIVERY_TICK: Duration = Duration::from_secs(3);

/// How long to wait before polling again while no bot token is saved, or
/// after Telegram refused the token.
const IDLE: Duration = Duration::from_secs(10);

/// How long to wait after a poll failed in a way worth retrying.
const BACKOFF: Duration = Duration::from_secs(5);

/// Skips the feedback a research run would take.
const SKIP: &str = "/lewati";

/// Withdraws a feedback request.
const CANCEL: &str = "/batal";

/// The bot: turns updates from the chat into Studio commands and replies.
#[derive(Clone)]
pub struct Bot {
    studio: Studio,
}

/// What a button press did: the short answer shown in the chat, whether
/// the message's buttons are done with, and a reply, if any.
struct Answer {
    toast: String,
    done: bool,
    reply: Option<Message>,
}

impl Answer {
    fn done(toast: &str, title: &str, line: impl Into<String>) -> Self {
        Self {
            toast: toast.to_owned(),
            done: true,
            reply: Some(message(title, line)),
        }
    }

    /// The gate was answered already (on the web, or by another press).
    fn stale(toast: &str) -> Self {
        Self {
            toast: toast.to_owned(),
            done: true,
            reply: None,
        }
    }
}

fn message(title: &str, line: impl Into<String>) -> Message {
    Message {
        title: title.to_owned(),
        lines: vec![line.into()],
        buttons: Vec::new(),
    }
}

impl Bot {
    /// A bot that talks to Telegram through `studio`.
    pub fn new(studio: Studio) -> Self {
        Self { studio }
    }

    /// Fetches the updates after `offset`, waiting up to `wait`, and
    /// handles each; moves `offset` past them.
    pub async fn poll(
        &self,
        offset: &mut Option<i64>,
        wait: Duration,
    ) -> Result<(), ProviderError> {
        let updates = self.studio.telegram_updates(*offset, wait).await?;
        for update in updates {
            *offset = Some(update.id + 1);
            if let Err(error) = self.handle(&update).await {
                tracing::error!(%error, "Telegram update not handled");
            }
        }
        Ok(())
    }

    /// Handles one update from Telegram.
    pub async fn handle(&self, update: &Update) -> Result<(), studio::Error> {
        match &update.event {
            UpdateEvent::Text { chat, text } => self.text(chat, text.trim()).await,
            UpdateEvent::ButtonPressed {
                callback,
                chat,
                message,
                data,
            } => {
                if self.studio.telegram_chat().await? != Some(chat.id) {
                    return Ok(());
                }
                // Any press ends a pending feedback request.
                self.studio.take_telegram_feedback().await?;
                let answer = match TelegramAction::parse(data) {
                    Some(action) => self.act(action).await?,
                    None => Answer::stale("Tombol ini tidak dikenal."),
                };
                self.deliver(
                    self.studio
                        .answer_telegram_button(callback, &answer.toast)
                        .await,
                );
                if answer.done {
                    self.deliver(self.studio.remove_telegram_buttons(chat.id, *message).await);
                }
                if let Some(reply) = answer.reply {
                    self.reply(chat.id, &reply).await;
                }
                Ok(())
            }
            UpdateEvent::Other => Ok(()),
        }
    }

    async fn text(&self, chat: &Chat, text: &str) -> Result<(), studio::Error> {
        let mut words = text.split_whitespace();
        let command = words.next().unwrap_or_default();
        if command == "/start" || command.starts_with("/start@") {
            // `/start <code>`: the code the settings page shows (a t.me
            // deep link sends it the same way).
            let code = words.next().unwrap_or_default();
            match self.studio.link_telegram_chat(chat, code).await? {
                ChatLink::Linked => {
                    let reply = message(
                        "✅ Terhubung dengan AI Video Studio",
                        "Notifikasi akan dikirim ke chat ini. Idea & Story Gate bisa dijawab dari sini.",
                    );
                    self.reply(chat.id, &reply).await;
                }
                ChatLink::AlreadyLinked => {
                    let reply = message("Chat ini sudah terhubung", "Notifikasi dikirim ke sini.");
                    self.reply(chat.id, &reply).await;
                }
                ChatLink::Refused => {}
            }
            return Ok(());
        }
        if self.studio.telegram_chat().await? != Some(chat.id) {
            return Ok(());
        }
        let reply = match self.studio.take_telegram_feedback().await? {
            Some(request) => self.feedback(request, text).await?,
            None => message(
                "Gunakan tombol di bawah notifikasi",
                "Idea & Story Gate dijawab dengan tombolnya; Storyboard Gate di web UI.",
            ),
        };
        self.reply(chat.id, &reply).await;
        Ok(())
    }

    /// The next chat message after a revision or research-again press.
    async fn feedback(
        &self,
        request: FeedbackRequest,
        text: &str,
    ) -> Result<Message, studio::Error> {
        let id = request.production;
        if text == CANCEL {
            return Ok(message("Dibatalkan", "Gate tetap menunggu jawaban Anda."));
        }
        Ok(match request.gate {
            Gate::Story => match self.studio.request_story_revision(id, text).await {
                Ok(()) => {
                    let revision = self
                        .studio
                        .story_review(id)
                        .await?
                        .map_or(1, |review| review.revisions);
                    message(
                        &format!("✍️ Revisi #{revision} berjalan…"),
                        "Anda akan diberi tahu saat Story baru siap.",
                    )
                }
                Err(StoryGateError::FeedbackMissing) => {
                    self.studio.ask_telegram_feedback(request).await?;
                    message("Feedback kosong", "Kirim feedback revisi untuk Story ini:")
                }
                Err(StoryGateError::Studio(error)) => return Err(error),
                Err(_) => message("Story Gate ini sudah dijawab", "Feedback tidak dipakai."),
            },
            Gate::Idea => {
                let guidance = (text != SKIP).then_some(text);
                match self.studio.research_again(id, guidance).await {
                    Ok(()) => message(
                        "🔎 Riset ulang berjalan…",
                        "Anda akan diberi tahu saat Idea baru siap.",
                    ),
                    Err(IdeaGateError::Studio(error)) => return Err(error),
                    Err(_) => message("Idea Gate ini sudah dijawab", "Arahan tidak dipakai."),
                }
            }
            Gate::Storyboard => message(
                "Storyboard Gate dijawab di web UI",
                "Feedback tidak dipakai.",
            ),
            Gate::Recording => message(
                "Recording Gate dijawab di web UI",
                "Feedback tidak dipakai.",
            ),
            Gate::CodedScenes => message(
                "Coded Scenes Gate dijawab di web UI",
                "Feedback tidak dipakai.",
            ),
        })
    }

    async fn act(&self, action: TelegramAction) -> Result<Answer, studio::Error> {
        Ok(match action {
            TelegramAction::ApproveStory(id) => match self.studio.approve_story(id).await {
                Ok(()) => Answer::done(
                    "Story disetujui",
                    "✓ Story disetujui",
                    "Produksi lanjut ke Suara.",
                ),
                Err(StoryGateError::Studio(error)) => return Err(error),
                Err(_) => Answer::stale("Story Gate ini sudah dijawab."),
            },
            TelegramAction::RejectStory(id) => match self.studio.reject_story(id).await {
                Ok(()) => Answer::done(
                    "Story ditolak",
                    "✕ Story ditolak",
                    "Produksi dihentikan di Story Gate.",
                ),
                Err(StoryGateError::Studio(error)) => return Err(error),
                Err(_) => Answer::stale("Story Gate ini sudah dijawab."),
            },
            TelegramAction::ReviseStory(id) => {
                let waiting = self
                    .studio
                    .story_review(id)
                    .await?
                    .is_some_and(|review| review.state == StoryGateState::Waiting);
                if !waiting {
                    return Ok(Answer::stale("Story Gate ini sudah dijawab."));
                }
                self.ask(
                    id,
                    Gate::Story,
                    "Kirim feedback revisi untuk Story ini:",
                    CANCEL,
                )
                .await?
            }
            TelegramAction::ChooseIdea(id, idea) => {
                let title = self
                    .studio
                    .idea_gate(id)
                    .await?
                    .and_then(|gate| gate.ideas.into_iter().find(|offered| offered.id == idea))
                    .map(|offered| offered.title);
                match self.studio.choose_idea(id, idea).await {
                    Ok(()) => Answer::done(
                        "Idea dipilih",
                        "✓ Idea dipilih",
                        format!("{} · produksi lanjut ke Story.", title.unwrap_or_default()),
                    ),
                    Err(IdeaGateError::Studio(error)) => return Err(error),
                    Err(IdeaGateError::IdeaNotFound) => {
                        Answer::stale("Idea ini tidak lagi ditawarkan.")
                    }
                    Err(_) => Answer::stale("Idea Gate ini sudah dijawab."),
                }
            }
            TelegramAction::ResearchAgain(id) => {
                let waiting = self
                    .studio
                    .idea_gate(id)
                    .await?
                    .is_some_and(|gate| gate.state == IdeaGateState::Waiting);
                if !waiting {
                    return Ok(Answer::stale("Idea Gate ini sudah dijawab."));
                }
                self.ask(id, Gate::Idea, "Kirim arahan untuk riset ulang:", SKIP)
                    .await?
            }
            TelegramAction::RejectIdeas(id) => match self.studio.reject_ideas(id).await {
                Ok(()) => Answer::done(
                    "Semua Idea ditolak",
                    "✕ Semua Idea ditolak",
                    "Produksi dihentikan di Idea Gate.",
                ),
                Err(IdeaGateError::Studio(error)) => return Err(error),
                Err(_) => Answer::stale("Idea Gate ini sudah dijawab."),
            },
            TelegramAction::ApproveCodedScenes(id) => {
                match self.studio.approve_coded_scenes(id).await {
                    Ok(()) => {
                        let scenes = self
                            .studio
                            .coded_scenes_gate(id)
                            .await?
                            .map_or(0, |gate| gate.scenes.len());
                        Answer::done(
                            "Coded Scenes disetujui",
                            "✅ Coded Scenes disetujui",
                            format!(
                                "Render dimulai · {scenes} Scene. Satu render berjalan sekaligus."
                            ),
                        )
                    }
                    Err(CodedScenesGateError::Studio(error)) => return Err(error),
                    Err(_) => Answer::stale("Coded Scenes Gate ini sudah dijawab."),
                }
            }
            TelegramAction::RetryProduction(id) => match self.studio.retry_production(id).await {
                Ok(()) => {
                    let step = self
                        .studio
                        .production(id)
                        .await?
                        .map(|production| production.step.label())
                        .unwrap_or_default();
                    Answer::done(
                        "Dicoba lagi",
                        "🔁 Produksi dicoba lagi",
                        format!("Mulai lagi dari langkah {step}."),
                    )
                }
                Err(RetryProductionError::Studio(error)) => return Err(error),
                Err(_) => Answer::stale("Produksi ini tidak sedang gagal."),
            },
        })
    }

    /// Asks for feedback on `gate`: the next chat message gives it.
    async fn ask(
        &self,
        production: ProductionId,
        gate: Gate,
        prompt: &str,
        way_out: &str,
    ) -> Result<Answer, studio::Error> {
        self.studio
            .ask_telegram_feedback(FeedbackRequest { production, gate })
            .await?;
        let hint = if way_out == SKIP {
            format!("Balas dengan pesan berikutnya, atau {SKIP} untuk riset ulang tanpa arahan.")
        } else {
            format!("Balas dengan pesan berikutnya, atau {CANCEL} untuk membatalkan.")
        };
        Ok(Answer {
            toast: "Menunggu pesan Anda".to_owned(),
            // The buttons stay: the gate is not answered yet.
            done: false,
            reply: Some(message(prompt, hint)),
        })
    }

    async fn reply(&self, chat: i64, message: &Message) {
        self.deliver(self.studio.send_telegram_reply(chat, message).await);
    }

    /// Replies are best effort: a failure is logged, not retried.
    fn deliver(&self, result: Result<(), ProviderError>) {
        if let Err(error) = result {
            tracing::warn!(%error, "Telegram reply failed");
        }
    }
}

/// The `serve` role's Telegram loops: polls the bot's updates while a bot
/// token is saved, and delivers due notifications, until `shutdown`.
pub async fn run(studio: Studio, shutdown: watch::Receiver<bool>) {
    tracing::info!("Telegram bot started");
    tokio::join!(
        poll_loop(Bot::new(studio.clone()), shutdown.clone()),
        delivery_loop(studio, shutdown),
    );
    tracing::info!("Telegram bot stopped");
}

async fn poll_loop(bot: Bot, mut shutdown: watch::Receiver<bool>) {
    let mut offset = None;
    loop {
        let pause = match bot.studio.api_key(Provider::Telegram).await {
            Ok(Some(_)) => {
                let poll = bot.poll(&mut offset, POLL_WAIT);
                tokio::select! {
                    result = poll => match result {
                        Ok(()) => Duration::ZERO,
                        Err(error) if error.retryable => {
                            tracing::warn!(%error, "Telegram poll failed; retrying");
                            BACKOFF
                        }
                        Err(error) => {
                            tracing::error!(%error, "Telegram poll refused");
                            IDLE
                        }
                    },
                    _ = shutdown.wait_for(|stop| *stop) => return,
                }
            }
            Ok(None) => IDLE,
            Err(error) => {
                tracing::error!(%error, "reading the Telegram bot token failed");
                IDLE
            }
        };
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            _ = shutdown.wait_for(|stop| *stop) => return,
        }
    }
}

async fn delivery_loop(studio: Studio, mut shutdown: watch::Receiver<bool>) {
    loop {
        if let Err(error) = studio.deliver_notifications().await {
            tracing::error!(%error, "delivering Telegram notifications failed");
        }
        tokio::select! {
            () = tokio::time::sleep(DELIVERY_TICK) => {}
            _ = shutdown.wait_for(|stop| *stop) => return,
        }
    }
}
