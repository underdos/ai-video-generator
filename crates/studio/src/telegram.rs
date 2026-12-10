//! Telegram notifications and gate actions (S2-06, S2-07; US 87–90).
//!
//! The Operator saves a bot token (a provider key, checked with `getMe`),
//! then sends `/start <code>` to the bot, with the one-time code the
//! settings page shows ([`Studio::telegram_link_code`]): that chat is
//! linked, and the bot answers no other. Without the code nobody else can
//! link first and answer gates (US 2). While a chat is linked, the pipeline writes a notification row
//! for each event whose toggle is on (a Production waiting at a Review Gate,
//! a Final Video ready, a Production failed, an Autopilot approval), and
//! [`Studio::deliver_notifications`] sends them, building each message from
//! the Production as it is at that moment. Spending thresholds (80% and
//! 100% of the Monthly Spending Limit) are noticed by the deliverer itself,
//! once per month and limit. Autopilot approvals go out as one summary a
//! day, at [`AUTOPILOT_SUMMARY_HOUR`] WIB.
//!
//! Idea and Story Gate messages carry inline buttons ([`TelegramAction`]);
//! the Telegram bot turns a press into the matching Studio command. A
//! revision asks for feedback first: the next chat message answers it
//! ([`Studio::ask_telegram_feedback`]). Storyboard Gate and Final Video
//! messages link to the web UI, at the address the Operator's browser last
//! reached it by.

use std::sync::Arc;

use providers::ProviderError;
use providers::telegram::{Button, Chat, Message, TelegramApi, Update};
use sqlx::{PgConnection, Row};
use time::{OffsetDateTime, Time};

use crate::CodedGateScene;
use crate::api_keys::ApiKeyState;
use crate::pipeline::clock_time;
use crate::{
    Error, Gate, IdeaId, ProductionId, ProductionStatus, Provider, SCHEDULE_OFFSET, Studio,
};

/// The hour (WIB) the daily Autopilot summary goes out.
pub const AUTOPILOT_SUMMARY_HOUR: u8 = 20;

/// How often a notification is tried before it is given up.
pub const NOTIFICATION_ATTEMPTS: i32 = 5;

/// How long after a failure worth retrying a notification is tried again.
const RETRY_AFTER: time::Duration = time::Duration::seconds(30);

/// Autopilot approvals listed by name in the daily summary.
const SUMMARY_LISTED: usize = 10;

/// How long a link code works after it is first shown.
pub const LINK_CODE_LIFETIME: time::Duration = time::Duration::minutes(15);

/// Characters of a link code: lowercase letters and digits, without the
/// look-alikes `0 o 1 l i`.
const LINK_CODE_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

/// Characters in a link code.
const LINK_CODE_LENGTH: usize = 10;

/// The one-time code that links the Operator's chat: sent as
/// `/start <code>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramLinkCode {
    pub code: String,
    pub expires_at: OffsetDateTime,
}

fn new_link_code() -> String {
    use argon2::password_hash::rand_core::{OsRng, RngCore};
    let mut code = String::with_capacity(LINK_CODE_LENGTH);
    // Rejection sampling keeps every character equally likely.
    let limit = u8::MAX - u8::MAX % LINK_CODE_ALPHABET.len() as u8;
    while code.len() < LINK_CODE_LENGTH {
        let mut byte = [0u8; 1];
        OsRng.fill_bytes(&mut byte);
        if byte[0] < limit {
            code.push(char::from(
                LINK_CODE_ALPHABET[usize::from(byte[0]) % LINK_CODE_ALPHABET.len()],
            ));
        }
    }
    code
}

/// Which events the Operator wants a message for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationToggles {
    /// A Production waits at a Review Gate.
    pub gate_waiting: bool,
    pub final_video: bool,
    /// A Production failed.
    pub failed: bool,
    /// The month's spending reached 80% or 100% of the limit.
    pub spending: bool,
    /// A daily summary of what Autopilot approved.
    pub autopilot_summary: bool,
}

impl Default for NotificationToggles {
    fn default() -> Self {
        Self {
            gate_waiting: true,
            final_video: true,
            failed: true,
            spending: true,
            autopilot_summary: false,
        }
    }
}

/// The chat the bot answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedChat {
    pub id: i64,
    pub name: String,
    pub linked_at: OffsetDateTime,
}

/// The Telegram settings tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramSettings {
    /// The bot token, masked.
    pub token: ApiKeyState,
    /// The bot's `@username` (without the `@`), once known.
    pub bot_username: Option<String>,
    pub chat: Option<LinkedChat>,
    pub notifications: NotificationToggles,
    /// Where messages link to: the web UI as the Operator's browser last
    /// reached it.
    pub web_url: Option<String>,
}

/// What `/start <code>` from a chat did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatLink {
    /// The chat is now the linked one.
    Linked,
    /// It already was.
    AlreadyLinked,
    /// Another chat is linked, the code is missing, wrong, or expired, or
    /// it is not a private chat: ignore it.
    Refused,
}

/// Why the test message did not go out.
#[derive(Debug, thiserror::Error)]
pub enum TelegramTestError {
    #[error("no chat is linked")]
    NotLinked,
    #[error("Telegram refused the message: {0}")]
    Provider(String),
    #[error(transparent)]
    Studio(#[from] Error),
}

/// A gate whose feedback the next chat message gives: a Story revision or
/// guidance for researching Ideas again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedbackRequest {
    pub production: ProductionId,
    /// [`Gate::Story`] or [`Gate::Idea`].
    pub gate: Gate,
}

/// What an inline button under a notification does. Its
/// [`data`](Self::data) travels through Telegram and back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelegramAction {
    ApproveStory(ProductionId),
    RejectStory(ProductionId),
    /// Asks for feedback, then requests the revision.
    ReviseStory(ProductionId),
    ChooseIdea(ProductionId, IdeaId),
    /// Asks for guidance, then researches again.
    ResearchAgain(ProductionId),
    RejectIdeas(ProductionId),
    RetryProduction(ProductionId),
    /// "Setujui semua" under the Coded Scenes previews.
    ApproveCodedScenes(ProductionId),
}

impl TelegramAction {
    /// The button's callback data (well under Telegram's 64 bytes).
    pub fn data(self) -> String {
        match self {
            TelegramAction::ApproveStory(id) => format!("sa:{}", id.get()),
            TelegramAction::RejectStory(id) => format!("sr:{}", id.get()),
            TelegramAction::ReviseStory(id) => format!("sv:{}", id.get()),
            TelegramAction::ChooseIdea(id, idea) => format!("ic:{}:{}", id.get(), idea.get()),
            TelegramAction::ResearchAgain(id) => format!("iv:{}", id.get()),
            TelegramAction::RejectIdeas(id) => format!("ir:{}", id.get()),
            TelegramAction::RetryProduction(id) => format!("pr:{}", id.get()),
            TelegramAction::ApproveCodedScenes(id) => format!("ca:{}", id.get()),
        }
    }

    pub fn parse(data: &str) -> Option<Self> {
        let mut parts = data.split(':');
        let kind = parts.next()?;
        let id = ProductionId::from(parts.next()?.parse::<i64>().ok()?);
        let action = match kind {
            "sa" => TelegramAction::ApproveStory(id),
            "sr" => TelegramAction::RejectStory(id),
            "sv" => TelegramAction::ReviseStory(id),
            "ic" => {
                TelegramAction::ChooseIdea(id, IdeaId::from(parts.next()?.parse::<i64>().ok()?))
            }
            "iv" => TelegramAction::ResearchAgain(id),
            "ir" => TelegramAction::RejectIdeas(id),
            "pr" => TelegramAction::RetryProduction(id),
            "ca" => TelegramAction::ApproveCodedScenes(id),
            _ => return None,
        };
        parts.next().is_none().then_some(action)
    }

    fn button(self, label: impl Into<String>) -> Button {
        Button::Action {
            label: label.into(),
            data: self.data(),
        }
    }
}

/// An event the pipeline reports, written as a notification row when a
/// chat is linked and the event's toggle is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotificationEvent {
    GateWaiting(Gate),
    FinalVideo,
    Failed,
    /// Autopilot passed the gate; goes into the daily summary.
    AutopilotPassed(Gate),
    /// The Production paused for a budget decision (US 67).
    BudgetPause,
    /// The Production paused: an Animated Still failed its Quality Check
    /// (US 75).
    QualityPause,
    /// Autopilot passed the Coded Scenes Gate: said at once when a Scene
    /// became a Title Card, because that deserves a look (spec #75, US 37).
    CodedAutopilot,
    /// The Production paused at the Claude subscription's usage limit
    /// until the given reset time (ADR-0007). Sent once per reset time,
    /// however many Productions pause for it.
    ClaudeLimit(OffsetDateTime),
    /// A regeneration at the Storyboard Gate stopped for lack of credit
    /// (spec #54, US 23–24): the activity note, which names the provider,
    /// the account and the provider's message. The Production stays at
    /// the gate.
    RegenerationOutOfCredit(String),
}

/// Records `event` of `production` for delivery, within the caller's
/// transaction. Nothing is written while no chat is linked or the event's
/// toggle is off.
pub(crate) async fn notify(
    conn: &mut PgConnection,
    production: ProductionId,
    event: NotificationEvent,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    let (kind, toggle, detail, dedupe_key) = match event {
        NotificationEvent::GateWaiting(gate) => {
            ("gate", "notify_gate", Some(gate.slug().to_owned()), None)
        }
        NotificationEvent::FinalVideo => ("final_video", "notify_final_video", None, None),
        NotificationEvent::Failed => ("failed", "notify_failed", None, None),
        NotificationEvent::BudgetPause => ("budget", "notify_gate", None, None),
        NotificationEvent::QualityPause => ("quality", "notify_gate", None, None),
        NotificationEvent::CodedAutopilot => ("coded_autopilot", "notify_gate", None, None),
        NotificationEvent::ClaudeLimit(until) => (
            "claude_limit",
            "notify_gate",
            None,
            Some(format!("claude_limit:{}", until.unix_timestamp())),
        ),
        NotificationEvent::RegenerationOutOfCredit(note) => {
            ("out_of_credit", "notify_failed", Some(note), None)
        }
        NotificationEvent::AutopilotPassed(gate) => (
            "autopilot",
            "notify_autopilot",
            Some(gate.slug().to_owned()),
            Some(format!("autopilot:{}:{}", production.get(), gate.slug())),
        ),
    };
    sqlx::query(&format!(
        "INSERT INTO telegram_notifications (kind, production_id, detail, dedupe_key, created_at, due_at) \
         SELECT $1, $2, $3, $4, $5, $5 FROM telegram_settings \
         WHERE chat_id IS NOT NULL AND {toggle} \
         ON CONFLICT (dedupe_key) DO NOTHING"
    ))
    .bind(kind)
    .bind(production.get())
    .bind(detail)
    .bind(dedupe_key)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// A pending notification row.
struct Pending {
    id: i64,
    kind: String,
    production: Option<ProductionId>,
    detail: Option<String>,
    attempts: i32,
}

/// "S2" or "S2, S4": the Scenes of `gate` made as Title Cards, if any.
fn title_card_scenes(gate: &crate::CodedScenesGate) -> Option<String> {
    let numbers: Vec<String> = gate
        .scenes
        .iter()
        .filter(|scene| scene.title_card)
        .map(|scene| format!("S{}", scene.number))
        .collect();
    (!numbers.is_empty()).then(|| numbers.join(", "))
}

/// The web UI's paths (mirroring the `web` crate's routes).
mod paths {
    pub fn production(id: i64) -> String {
        format!("/produksi/{id}")
    }
    pub fn idea_gate(id: i64) -> String {
        format!("/produksi/{id}/ide")
    }
    pub fn story_gate(id: i64) -> String {
        format!("/produksi/{id}/story")
    }
    pub fn storyboard_gate(id: i64) -> String {
        format!("/produksi/{id}/storyboard")
    }
    pub fn coded_scenes_gate(id: i64) -> String {
        format!("/produksi/{id}/coded")
    }
    pub fn recording_gate(id: i64) -> String {
        format!("/produksi/{id}/rekaman")
    }
    pub fn final_video(id: i64) -> String {
        format!("/produksi/{id}/final")
    }
    pub fn final_video_file(id: i64) -> String {
        format!("/media/produksi/{id}/final.mp4")
    }
}

impl Studio {
    /// Replaces how Studio talks to Telegram, e.g. with a stand-in in tests.
    pub fn with_telegram(mut self, telegram: Arc<dyn TelegramApi>) -> Self {
        self.telegram = telegram;
        self
    }

    /// The bot's updates after `offset`, waiting up to `wait` for one
    /// (the Telegram bot's long poll).
    pub async fn telegram_updates(
        &self,
        offset: Option<i64>,
        wait: std::time::Duration,
    ) -> Result<Vec<Update>, ProviderError> {
        self.telegram.updates(offset, wait).await
    }

    /// Sends `message` to `chat` as the bot (a reply in the chat).
    pub async fn send_telegram_reply(
        &self,
        chat: i64,
        message: &Message,
    ) -> Result<(), ProviderError> {
        self.telegram.send(chat, message).await.map(drop)
    }

    /// Answers the button press `callback`, showing `text` briefly.
    pub async fn answer_telegram_button(
        &self,
        callback: &str,
        text: &str,
    ) -> Result<(), ProviderError> {
        self.telegram.answer_button(callback, text).await
    }

    /// Removes the buttons under the bot's message `message` in `chat`.
    pub async fn remove_telegram_buttons(
        &self,
        chat: i64,
        message: i64,
    ) -> Result<(), ProviderError> {
        self.telegram.remove_buttons(chat, message).await
    }

    /// The Telegram settings tab.
    pub async fn telegram_settings(&self) -> Result<TelegramSettings, Error> {
        let row = sqlx::query(
            "SELECT bot_username, chat_id, chat_name, linked_at, notify_gate, notify_final_video, \
             notify_failed, notify_spending, notify_autopilot, web_url FROM telegram_settings",
        )
        .fetch_one(&self.pool)
        .await?;
        let token = self.api_key_state(Provider::Telegram).await?;
        let chat_id: Option<i64> = row.try_get("chat_id")?;
        let linked_at: Option<OffsetDateTime> = row.try_get("linked_at")?;
        Ok(TelegramSettings {
            token,
            bot_username: row.try_get("bot_username")?,
            chat: match (chat_id, linked_at) {
                (Some(id), Some(linked_at)) => Some(LinkedChat {
                    id,
                    name: row
                        .try_get::<Option<String>, _>("chat_name")?
                        .unwrap_or_default(),
                    linked_at,
                }),
                _ => None,
            },
            notifications: NotificationToggles {
                gate_waiting: row.try_get("notify_gate")?,
                final_video: row.try_get("notify_final_video")?,
                failed: row.try_get("notify_failed")?,
                spending: row.try_get("notify_spending")?,
                autopilot_summary: row.try_get("notify_autopilot")?,
            },
            web_url: row.try_get("web_url")?,
        })
    }

    /// Sets which events send a message.
    pub async fn set_telegram_notifications(
        &self,
        toggles: NotificationToggles,
    ) -> Result<(), Error> {
        sqlx::query(
            "UPDATE telegram_settings SET notify_gate = $1, notify_final_video = $2, \
             notify_failed = $3, notify_spending = $4, notify_autopilot = $5",
        )
        .bind(toggles.gate_waiting)
        .bind(toggles.final_video)
        .bind(toggles.failed)
        .bind(toggles.spending)
        .bind(toggles.autopilot_summary)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Records where the Operator's browser reached the web UI (e.g.
    /// `https://studio.example.com`), so messages can link to it. Ignored
    /// unless it is an `http(s)` origin.
    pub async fn set_telegram_web_url(&self, url: &str) -> Result<(), Error> {
        let url = url.trim().trim_end_matches('/');
        let valid = (url.starts_with("https://") || url.starts_with("http://"))
            && !url.contains(char::is_whitespace);
        if !valid {
            return Ok(());
        }
        sqlx::query("UPDATE telegram_settings SET web_url = $1 WHERE web_url IS DISTINCT FROM $1")
            .bind(url)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The code that links a chat (`/start <code>`), shown on the settings
    /// page while no chat is linked: the current one, or a new one once it
    /// expired or was used.
    pub async fn telegram_link_code(&self) -> Result<TelegramLinkCode, Error> {
        let now = self.clock.now();
        let row = sqlx::query(
            "UPDATE telegram_settings SET \
             link_code = CASE WHEN link_code_expires_at > $1 THEN link_code ELSE $2 END, \
             link_code_expires_at = CASE WHEN link_code_expires_at > $1 \
                 THEN link_code_expires_at ELSE $3 END \
             RETURNING link_code, link_code_expires_at",
        )
        .bind(now)
        .bind(new_link_code())
        .bind(now + LINK_CODE_LIFETIME)
        .fetch_one(&self.pool)
        .await?;
        Ok(TelegramLinkCode {
            code: row.try_get("link_code")?,
            expires_at: row.try_get("link_code_expires_at")?,
        })
    }

    /// `/start <code>` from `chat`: links it when no chat is linked yet and
    /// `code` is the current link code (which is then used up). Only
    /// one-to-one chats can be linked.
    pub async fn link_telegram_chat(&self, chat: &Chat, code: &str) -> Result<ChatLink, Error> {
        if !chat.private {
            return Ok(ChatLink::Refused);
        }
        match self.telegram_chat().await? {
            Some(id) if id == chat.id => Ok(ChatLink::AlreadyLinked),
            Some(_) => Ok(ChatLink::Refused),
            None => {
                let code = code.trim();
                if code.is_empty() {
                    return Ok(ChatLink::Refused);
                }
                let updated = sqlx::query(
                    "UPDATE telegram_settings SET chat_id = $1, chat_name = $2, linked_at = $3, \
                     link_code = NULL, link_code_expires_at = NULL \
                     WHERE chat_id IS NULL AND link_code = $4 AND link_code_expires_at > $3",
                )
                .bind(chat.id)
                .bind(&chat.name)
                .bind(self.clock.now())
                .bind(code)
                .execute(&self.pool)
                .await?;
                if updated.rows_affected() == 0 {
                    return Ok(ChatLink::Refused);
                }
                tracing::info!("Telegram chat linked");
                Ok(ChatLink::Linked)
            }
        }
    }

    /// Unlinks the chat: no more messages until another `/start <code>`.
    pub async fn unlink_telegram_chat(&self) -> Result<(), Error> {
        sqlx::query(
            "UPDATE telegram_settings SET chat_id = NULL, chat_name = NULL, linked_at = NULL, \
             feedback_production = NULL, feedback_gate = NULL",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The linked chat's id, if any: the only chat the bot answers.
    pub async fn telegram_chat(&self) -> Result<Option<i64>, Error> {
        Ok(sqlx::query_scalar("SELECT chat_id FROM telegram_settings")
            .fetch_one(&self.pool)
            .await?)
    }

    /// The bot token changed: learn who the bot is now, and unlink the chat
    /// if it is another bot (its chats are not this one's).
    pub(crate) async fn telegram_bot_changed(&self) -> Result<(), Error> {
        let bot = match self.telegram.bot_info().await {
            Ok(bot) => bot,
            Err(error) => {
                tracing::warn!(%error, "could not ask Telegram who the bot is");
                return Ok(());
            }
        };
        sqlx::query(
            "UPDATE telegram_settings SET \
             chat_id = CASE WHEN bot_id IS DISTINCT FROM $1 THEN NULL ELSE chat_id END, \
             chat_name = CASE WHEN bot_id IS DISTINCT FROM $1 THEN NULL ELSE chat_name END, \
             linked_at = CASE WHEN bot_id IS DISTINCT FROM $1 THEN NULL ELSE linked_at END, \
             bot_id = $1, bot_username = $2",
        )
        .bind(bot.id)
        .bind(&bot.username)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Sends a test message to the linked chat.
    pub async fn send_telegram_test(&self) -> Result<(), TelegramTestError> {
        let chat = self
            .telegram_chat()
            .await?
            .ok_or(TelegramTestError::NotLinked)?;
        let message = Message {
            title: "👋 Pesan tes dari AI Video Studio".into(),
            lines: vec!["Notifikasi Telegram sudah tersambung ke chat ini.".into()],
            buttons: Vec::new(),
        };
        self.telegram
            .send(chat, &message)
            .await
            .map(drop)
            .map_err(|error| TelegramTestError::Provider(error.message))
    }

    /// The next chat message answers `request` (a Story revision's
    /// feedback, or guidance for researching Ideas again).
    pub async fn ask_telegram_feedback(&self, request: FeedbackRequest) -> Result<(), Error> {
        sqlx::query("UPDATE telegram_settings SET feedback_production = $1, feedback_gate = $2")
            .bind(request.production.get())
            .bind(request.gate.slug())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The feedback the next chat message answers, if one was asked for;
    /// asking is over either way.
    pub async fn take_telegram_feedback(&self) -> Result<Option<FeedbackRequest>, Error> {
        let mut tx = self.pool.begin().await?;
        let row: (Option<i64>, Option<String>) = sqlx::query_as(
            "SELECT feedback_production, feedback_gate FROM telegram_settings FOR UPDATE",
        )
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE telegram_settings SET feedback_production = NULL, feedback_gate = NULL",
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(match row {
            (Some(production), Some(gate)) => Gate::from_slug(&gate).map(|gate| FeedbackRequest {
                production: production.into(),
                gate,
            }),
            _ => None,
        })
    }

    /// Sends every notification that is due to the linked chat; returns
    /// how many went out. Notices spending thresholds first, and sends the
    /// daily Autopilot summary when it is due. A failure worth retrying
    /// leaves the rest for the next call.
    pub async fn deliver_notifications(&self) -> Result<u32, Error> {
        self.notice_spending().await?;
        let mut sent = 0;
        loop {
            let now = self.clock.now();
            let mut tx = self.pool.begin().await?;
            let row = sqlx::query(
                "SELECT id, kind, production_id, detail, attempts FROM telegram_notifications \
                 WHERE state = 'pending' AND kind <> 'autopilot' AND due_at <= $1 \
                 ORDER BY id LIMIT 1 FOR UPDATE SKIP LOCKED",
            )
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(row) = row else {
                break;
            };
            let pending = Pending {
                id: row.try_get("id")?,
                kind: row.try_get("kind")?,
                production: row
                    .try_get::<Option<i64>, _>("production_id")?
                    .map(ProductionId::from),
                detail: row.try_get("detail")?,
                attempts: row.try_get("attempts")?,
            };
            let chat = self.telegram_chat().await?;
            let message = match chat {
                Some(_) => self.notification_message(&pending).await?,
                None => None,
            };
            let (Some(chat), Some(message)) = (chat, message) else {
                mark(&mut tx, pending.id, "skipped", None, now).await?;
                tx.commit().await?;
                continue;
            };
            // A retry comes after the previews went out already.
            if pending.attempts == 0
                && pending.detail.as_deref() == Some(Gate::CodedScenes.slug())
                && let Some(production) = pending.production.filter(|_| pending.kind == "gate")
            {
                self.send_coded_previews(chat, production).await?;
            }
            match self.telegram.send(chat, &message).await {
                Ok(_) => {
                    mark(&mut tx, pending.id, "sent", None, now).await?;
                    tx.commit().await?;
                    sent += 1;
                }
                Err(error) => {
                    let stop = self
                        .notification_failed(&mut tx, &pending, &error, now)
                        .await?;
                    tx.commit().await?;
                    if stop {
                        return Ok(sent);
                    }
                }
            }
        }
        if self.send_autopilot_summary().await? {
            sent += 1;
        }
        Ok(sent)
    }

    /// Sends the 480p preview of each Coded Scene of `production` to
    /// `chat`, in Scene order, ahead of the Coded Scenes Gate message
    /// (spec #75, US 37). A preview Telegram would refuse for its size, or
    /// that could not be sent, goes as a message with a link to the gate
    /// page instead. Best effort: the gate message follows either way.
    async fn send_coded_previews(&self, chat: i64, production: ProductionId) -> Result<(), Error> {
        let Some(gate) = self.coded_scenes_gate(production).await? else {
            return Ok(());
        };
        let web: Option<String> = sqlx::query_scalar("SELECT web_url FROM telegram_settings")
            .fetch_one(&self.pool)
            .await?;
        let previews: Vec<(i64, Option<String>)> = sqlx::query_as(
            "SELECT id, coded_preview_asset FROM scenes WHERE production_id = $1 ORDER BY position",
        )
        .bind(production.get())
        .fetch_all(&self.pool)
        .await?;
        let (full_width, full_height) = gate.aspect_ratio.frame_size();
        let (width, height) =
            renderer::RenderRequest::new("", full_width, full_height).preview_size();
        let limit = self.telegram.video_limit();
        for scene in &gate.scenes {
            let millis = i64::try_from(scene.duration.as_millis()).unwrap_or(i64::MAX);
            let heading = format!(
                "S{} · {} · {}",
                scene.number,
                clock_time(millis),
                if scene.title_card {
                    "Title Card"
                } else {
                    "480p"
                }
            );
            let key = previews
                .iter()
                .find(|(id, _)| *id == scene.id.get())
                .and_then(|(_, key)| key.as_deref());
            let file = match key {
                Some(key) => self.production_asset(production, key).await?,
                None => None,
            };
            let size = match &file {
                Some(path) => tokio::fs::metadata(path).await.ok().map(|meta| meta.len()),
                None => None,
            };
            let problem = match (&file, size) {
                (Some(path), Some(size)) if size <= limit => {
                    let video = providers::telegram::Video {
                        path: path.clone(),
                        caption: heading.clone(),
                        width,
                        height,
                        duration_secs: u32::try_from((millis + 999) / 1000).unwrap_or(u32::MAX),
                    };
                    match self.telegram.send_video(chat, &video).await {
                        Ok(_) => continue,
                        Err(error) => {
                            tracing::warn!(scene = scene.number, %error, "Coded Scene preview not sent");
                            "Pratinjau tidak bisa dikirim ke Telegram, jadi diputar di web."
                                .to_owned()
                        }
                    }
                }
                (Some(_), Some(size)) => format!(
                    "Pratinjau {} MB melebihi batas video Telegram ({} MB), jadi diputar di web.",
                    size.div_ceil(1_000_000),
                    limit / 1_000_000
                ),
                _ => "Pratinjau belum tersedia, jadi diputar di web.".to_owned(),
            };
            let mut lines = vec![problem];
            let buttons = match &web {
                Some(web) => vec![vec![Button::Link {
                    label: format!("Putar S{} di web ↗", scene.number),
                    url: format!("{web}{}", paths::coded_scenes_gate(production.get())),
                }]],
                None => {
                    lines.push("Buka Coded Scenes Gate di web UI untuk memutarnya.".into());
                    Vec::new()
                }
            };
            let message = Message {
                title: heading,
                lines,
                buttons,
            };
            if let Err(error) = self.telegram.send(chat, &message).await {
                tracing::warn!(scene = scene.number, %error, "Coded Scene preview link not sent");
            }
        }
        Ok(())
    }

    /// Records a failed send; true when the rest should wait (the failure
    /// is worth retrying, so Telegram or the network is the trouble).
    async fn notification_failed(
        &self,
        tx: &mut PgConnection,
        pending: &Pending,
        error: &ProviderError,
        now: OffsetDateTime,
    ) -> Result<bool, Error> {
        let attempts = pending.attempts + 1;
        if error.retryable && attempts < NOTIFICATION_ATTEMPTS {
            tracing::warn!(notification = pending.id, %error, "Telegram notification failed; retrying");
            sqlx::query(
                "UPDATE telegram_notifications SET attempts = $2, error = $3, due_at = $4 WHERE id = $1",
            )
            .bind(pending.id)
            .bind(attempts)
            .bind(&error.message)
            .bind(now + RETRY_AFTER * attempts)
            .execute(&mut *tx)
            .await?;
            return Ok(true);
        }
        tracing::error!(notification = pending.id, %error, "Telegram notification given up");
        sqlx::query("UPDATE telegram_notifications SET attempts = $2 WHERE id = $1")
            .bind(pending.id)
            .bind(attempts)
            .execute(&mut *tx)
            .await?;
        mark(tx, pending.id, "failed", Some(&error.message), now).await?;
        Ok(error.retryable)
    }

    /// Writes a spending notification for each threshold the month's
    /// spending has reached, once per month and limit.
    async fn notice_spending(&self) -> Result<(), Error> {
        let wanted: bool = sqlx::query_scalar(
            "SELECT chat_id IS NOT NULL AND notify_spending FROM telegram_settings",
        )
        .fetch_one(&self.pool)
        .await?;
        if !wanted {
            return Ok(());
        }
        let month = self.monthly_spending().await?;
        let now = self.clock.now();
        for (threshold, reached) in [
            (
                crate::SPENDING_WARNING_PERCENT,
                month.percent() >= crate::SPENDING_WARNING_PERCENT,
            ),
            (100, month.reached),
        ] {
            if !reached {
                continue;
            }
            // Reaching both at once sends only the limit.
            let state = if threshold < 100 && month.reached {
                "skipped"
            } else {
                "pending"
            };
            sqlx::query(
                "INSERT INTO telegram_notifications (kind, detail, dedupe_key, created_at, due_at, state) \
                 VALUES ('spending', $1, $2, $3, $3, $4) ON CONFLICT (dedupe_key) DO NOTHING",
            )
            .bind(threshold.to_string())
            .bind(format!(
                "spending:{}:{threshold}:{}",
                month.month.unix_timestamp(),
                month.limit.cents()
            ))
            .bind(now)
            .bind(state)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// The message for `pending`, as things stand now; `None` when it no
    /// longer applies (the gate was answered meanwhile, the Production is
    /// gone).
    async fn notification_message(&self, pending: &Pending) -> Result<Option<Message>, Error> {
        let web: Option<String> = sqlx::query_scalar("SELECT web_url FROM telegram_settings")
            .fetch_one(&self.pool)
            .await?;
        let link = |label: &str, path: String| {
            web.as_ref().map(|web| Button::Link {
                label: label.to_owned(),
                url: format!("{web}{path}"),
            })
        };
        if pending.kind == "spending" {
            return Ok(Some(
                self.spending_message(pending.detail.as_deref()).await?,
            ));
        }
        let Some(id) = pending.production else {
            return Ok(None);
        };
        let Some(production) = self.production(id).await? else {
            return Ok(None);
        };
        let title = if production.idea.trim().is_empty() {
            "Riset tren".to_owned()
        } else {
            production.idea.clone()
        };
        let niche = if production.dry_run {
            format!("{} · Dry Run", production.niche_name)
        } else {
            production.niche_name.clone()
        };
        let message = match pending.kind.as_str() {
            "gate" => {
                let Some(gate) = pending.detail.as_deref().and_then(Gate::from_slug) else {
                    return Ok(None);
                };
                if production.status != ProductionStatus::Waiting
                    || production.step != gate.step()
                    || production.budget_pause.is_some()
                {
                    return Ok(None);
                }
                match gate {
                    Gate::Story => {
                        let Some(review) = self.story_review(id).await? else {
                            return Ok(None);
                        };
                        let mut lines = vec![format!("{niche} · “{title}”")];
                        if review.revisions > 0 {
                            lines.push(format!("Hasil Revisi #{}", review.revisions));
                        }
                        if let Some(hook) =
                            review.scenes.first().and_then(|scene| scene.lines.first())
                        {
                            lines.push(format!("Hook: “{}”", hook.text));
                        }
                        lines.push(format!(
                            "{} Scene · ≈{} · {} kata",
                            review.scenes.len(),
                            clock_time(i64::from(review.duration_ms)),
                            review.words
                        ));
                        let mut last_row = vec![TelegramAction::RejectStory(id).button("Tolak")];
                        last_row.extend(link("Buka di web ↗", paths::story_gate(id.get())));
                        Message {
                            title: "✋ Story Gate menunggu".into(),
                            lines,
                            buttons: vec![
                                vec![
                                    TelegramAction::ApproveStory(id).button("✓ Setujui"),
                                    TelegramAction::ReviseStory(id).button("Minta revisi"),
                                ],
                                last_row,
                            ],
                        }
                    }
                    Gate::Idea => {
                        let Some(gate) = self.idea_gate(id).await? else {
                            return Ok(None);
                        };
                        let mut lines =
                            vec![format!("{niche} · {} Idea dari riset", gate.ideas.len())];
                        let mut choose = Vec::new();
                        for (number, idea) in gate.ideas.iter().enumerate() {
                            let number = number + 1;
                            lines.push(format!("{number}. {} · skor {}", idea.title, idea.score));
                            choose.push(
                                TelegramAction::ChooseIdea(id, idea.id)
                                    .button(format!("Pilih {number}")),
                            );
                        }
                        let mut buttons = Vec::new();
                        if !choose.is_empty() {
                            buttons.push(choose);
                        }
                        buttons.push(vec![
                            TelegramAction::ResearchAgain(id).button("Riset ulang"),
                            TelegramAction::RejectIdeas(id).button("Tolak semua"),
                        ]);
                        buttons.extend(
                            link("Buka di web ↗", paths::idea_gate(id.get())).map(|b| vec![b]),
                        );
                        Message {
                            title: "✋ Idea Gate menunggu".into(),
                            lines,
                            buttons,
                        }
                    }
                    Gate::Recording => {
                        let Some(gate) = self.recording_gate(id).await? else {
                            return Ok(None);
                        };
                        let mut lines = vec![format!("{niche} · “{title}”")];
                        lines.push(format!(
                            "{} Line menunggu rekaman suara Anda",
                            gate.missing_takes()
                        ));
                        let open = link("Buka Recording Gate ↗", paths::recording_gate(id.get()));
                        if open.is_none() {
                            lines.push("Buka Recording Gate di web UI untuk merekam.".into());
                        }
                        Message {
                            title: "🎙️ Story siap direkam".into(),
                            lines,
                            buttons: open.map(|b| vec![b]).into_iter().collect(),
                        }
                    }
                    Gate::CodedScenes => {
                        let Some(gate) = self.coded_scenes_gate(id).await? else {
                            return Ok(None);
                        };
                        let mut lines = vec![format!("{niche} · “{title}”")];
                        let mut facts = format!(
                            "{} Scene · {}",
                            gate.scenes.len(),
                            clock_time(i64::try_from(gate.voiced.as_millis()).unwrap_or(i64::MAX))
                        );
                        if let Some(cards) = title_card_scenes(&gate) {
                            facts.push_str(&format!(" · {cards} jadi Title Card."));
                        }
                        lines.push(facts);
                        lines.push("Revisi per Scene hanya bisa di web.".into());
                        let open = link("Revisi di web ↗", paths::coded_scenes_gate(id.get()));
                        if open.is_none() {
                            lines.push("Buka Coded Scenes Gate di web UI untuk merevisi.".into());
                        }
                        let mut row =
                            vec![TelegramAction::ApproveCodedScenes(id).button("✓ Setujui semua")];
                        row.extend(open);
                        Message {
                            title: "🎬 Coded Scenes menunggu".into(),
                            lines,
                            buttons: vec![row],
                        }
                    }
                    Gate::Storyboard => {
                        let Some(board) = self.storyboard(id).await? else {
                            return Ok(None);
                        };
                        let mut lines = vec![format!(
                            "{niche} · “{title}” · {} Scene · perkiraan {}",
                            board.scenes.len(),
                            board.estimated_cost
                        )];
                        if let Some(downgrade) = &board.downgrade {
                            lines.push(format!(
                                "{} Scene di-Downgrade demi Video Budget",
                                downgrade.scenes.len()
                            ));
                        }
                        let open =
                            link("Buka Storyboard di web ↗", paths::storyboard_gate(id.get()));
                        if open.is_none() {
                            lines.push("Buka Storyboard Gate di web UI untuk menjawabnya.".into());
                        }
                        Message {
                            title: "✋ Storyboard Gate menunggu".into(),
                            lines,
                            buttons: open.map(|b| vec![b]).into_iter().collect(),
                        }
                    }
                }
            }
            "final_video" => {
                let mut facts = vec![format!("“{title}”")];
                if let Some(video) = self.final_video(id).await? {
                    let ms = i64::try_from(video.duration.as_millis()).unwrap_or(i64::MAX);
                    facts.push(clock_time(ms));
                }
                facts.push(production.format.aspect_ratio.to_string());
                facts.push(production.spent.to_string());
                let buttons: Vec<Button> = [
                    link("Unduh MP4", paths::final_video_file(id.get())),
                    link("Publish Kit", paths::final_video(id.get())),
                ]
                .into_iter()
                .flatten()
                .collect();
                Message {
                    title: "✅ Final Video siap".into(),
                    lines: vec![niche, facts.join(" · ")],
                    buttons: if buttons.is_empty() {
                        Vec::new()
                    } else {
                        vec![buttons]
                    },
                }
            }
            "failed" => {
                if production.status != ProductionStatus::Failed {
                    return Ok(None);
                }
                let error = production.error.clone().unwrap_or_default();
                let mut row = vec![TelegramAction::RetryProduction(id).button("Coba lagi")];
                row.extend(link("Buka di web ↗", paths::production(id.get())));
                Message {
                    title: if production.out_of_credit.is_some() {
                        "⛔ Kredit habis".into()
                    } else {
                        "⛔ Produksi gagal".into()
                    },
                    lines: vec![
                        niche,
                        format!("“{title}” · {} ({error})", production.step.label()),
                    ],
                    buttons: vec![row],
                }
            }
            "coded_autopilot" => {
                let Some(gate) = self.coded_scenes_gate(id).await? else {
                    return Ok(None);
                };
                let Some(cards) = title_card_scenes(&gate) else {
                    return Ok(None);
                };
                let marked: Vec<&CodedGateScene> = gate
                    .scenes
                    .iter()
                    .filter(|scene| scene.title_card)
                    .collect();
                let passed = gate.scenes.len() - marked.len();
                let label = match marked.as_slice() {
                    [only] => format!("Lihat S{} di web ↗", only.number),
                    _ => "Lihat Scene di web ↗".to_owned(),
                };
                let open = link(&label, paths::coded_scenes_gate(id.get()));
                let mut lines = vec![
                    format!("{niche} · “{title}”"),
                    format!(
                        "{passed} Scene lolos Quality Check. {cards} jadi Title Card — cek dan tulis ulang bila perlu."
                    ),
                ];
                if open.is_none() {
                    lines.push("Buka Coded Scenes Gate di web UI untuk melihatnya.".into());
                }
                Message {
                    title: "⚡ Autopilot menyetujui Coded Scenes".into(),
                    lines,
                    buttons: open.map(|b| vec![b]).into_iter().collect(),
                }
            }
            "budget" => {
                let Some(pause) = &production.budget_pause else {
                    return Ok(None);
                };
                let open = link("Putuskan di web ↗", paths::production(id.get()));
                let mut lines = vec![
                    format!("{niche} · “{title}”"),
                    format!(
                        "Perkiraan {} · Video Budget {} · terpakai {}",
                        pause.estimate, pause.video_budget, pause.spent
                    ),
                    "Semua Scene sudah Animated Still. Autopilot tidak berlaku untuk keputusan biaya."
                        .into(),
                ];
                if open.is_none() {
                    lines.push("Buka Produksi ini di web UI untuk memutuskan.".into());
                }
                Message {
                    title: "⚖️ Keputusan biaya menunggu".into(),
                    lines,
                    buttons: open.map(|b| vec![b]).into_iter().collect(),
                }
            }
            "quality" => {
                let pause = self
                    .quality_check(id)
                    .await?
                    .and_then(|report| report.pause);
                let Some(pause) = pause else {
                    return Ok(None);
                };
                let open = link("Putuskan di web ↗", paths::production(id.get()));
                let mut lines = vec![
                    format!("{niche} · “{title}”"),
                    format!(
                        "Scene {} gagal Quality Check, juga sebagai Animated Still: {}",
                        pause.scene,
                        pause.reasons.last().cloned().unwrap_or_default()
                    ),
                ];
                if open.is_none() {
                    lines.push("Buka Produksi ini di web UI untuk memutuskan.".into());
                }
                Message {
                    title: "🔍 Quality Check menunggu keputusan".into(),
                    lines,
                    buttons: open.map(|b| vec![b]).into_iter().collect(),
                }
            }
            "out_of_credit" => {
                let note = pending.detail.clone().unwrap_or_default();
                let open = link("Buka Storyboard di web ↗", paths::storyboard_gate(id.get()));
                Message {
                    title: "⛔ Kredit habis".into(),
                    lines: vec![
                        niche,
                        format!("“{title}” · {} ({note})", Gate::Storyboard.label()),
                    ],
                    buttons: open.map(|b| vec![b]).into_iter().collect(),
                }
            }
            "claude_limit" => {
                let Some(until) = production.claude_paused_until else {
                    return Ok(None);
                };
                let open = link("Buka di web ↗", paths::production(id.get()));
                Message {
                    title: "⏸ Kuota Claude habis".into(),
                    lines: vec![
                        format!("{niche} · “{title}”"),
                        format!(
                            "Produksi dijeda dan lanjut otomatis pukul {} WIB. Tidak pindah ke API key, jadi tidak ada tagihan tak terduga.",
                            crate::wib_clock(until)
                        ),
                    ],
                    buttons: open.map(|b| vec![b]).into_iter().collect(),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(message))
    }

    async fn spending_message(&self, threshold: Option<&str>) -> Result<Message, Error> {
        let month = self.monthly_spending().await?;
        let limit = crate::Cost::from(month.limit);
        Ok(if threshold == Some("100") {
            Message {
                title: "⛔ Monthly Spending Limit tercapai".into(),
                lines: vec![format!(
                    "{} dari {limit}. Produksi dijeda sampai bulan depan atau sampai batasnya dinaikkan.",
                    month.spent
                )],
                buttons: Vec::new(),
            }
        } else {
            Message {
                title: format!(
                    "⚠️ Pengeluaran bulan ini {}%",
                    crate::SPENDING_WARNING_PERCENT
                ),
                lines: vec![format!(
                    "{} dari {limit}. Jadwal tetap berjalan sampai 100%.",
                    month.spent
                )],
                buttons: Vec::new(),
            }
        })
    }

    /// Sends the daily Autopilot summary when it is due (the day's
    /// [`AUTOPILOT_SUMMARY_HOUR`] WIB has passed since the last one) and
    /// anything was approved before that hour.
    async fn send_autopilot_summary(&self) -> Result<bool, Error> {
        let now = self.clock.now();
        let local = now.to_offset(SCHEDULE_OFFSET);
        let at = Time::from_hms(AUTOPILOT_SUMMARY_HOUR, 0, 0)
            .map_err(|error| Error::Internal(error.to_string()))?;
        let mut due = local.replace_time(at);
        if due > local {
            due -= time::Duration::DAY;
        }
        let mut tx = self.pool.begin().await?;
        let settings: (Option<i64>, bool, Option<OffsetDateTime>) = sqlx::query_as(
            "SELECT chat_id, notify_autopilot, autopilot_summary_at FROM telegram_settings FOR UPDATE",
        )
        .fetch_one(&mut *tx)
        .await?;
        let (chat, wanted, last) = settings;
        if last.is_some_and(|last| last >= due) {
            return Ok(false);
        }
        let rows: Vec<(i64, i64, Option<String>)> = sqlx::query_as(
            "SELECT id, production_id, detail FROM telegram_notifications \
             WHERE state = 'pending' AND kind = 'autopilot' AND created_at <= $1 ORDER BY id",
        )
        .bind(due)
        .fetch_all(&mut *tx)
        .await?;
        if rows.is_empty() {
            return Ok(false);
        }
        let ids: Vec<i64> = rows.iter().map(|(id, ..)| *id).collect();
        let (Some(chat), true) = (chat, wanted) else {
            sqlx::query("UPDATE telegram_notifications SET state = 'skipped' WHERE id = ANY($1)")
                .bind(&ids)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(false);
        };
        let mut lines = vec![format!(
            "{} Review Gate disetujui otomatis sejak ringkasan terakhir:",
            rows.len()
        )];
        for (_, production, gate) in rows.iter().take(SUMMARY_LISTED) {
            let idea = match self.production(ProductionId::from(*production)).await? {
                Some(production) if !production.idea.trim().is_empty() => production.idea,
                _ => "Riset tren".to_owned(),
            };
            let gate = gate
                .as_deref()
                .and_then(Gate::from_slug)
                .map_or("Review Gate", Gate::label);
            lines.push(format!("• “{idea}” · {gate}"));
        }
        if rows.len() > SUMMARY_LISTED {
            lines.push(format!("… dan {} lainnya", rows.len() - SUMMARY_LISTED));
        }
        let message = Message {
            title: "🤖 Ringkasan Autopilot".into(),
            lines,
            buttons: Vec::new(),
        };
        match self.telegram.send(chat, &message).await {
            Ok(_) => {
                sqlx::query(
                    "UPDATE telegram_notifications SET state = 'sent', sent_at = $2 WHERE id = ANY($1)",
                )
                .bind(&ids)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                sqlx::query("UPDATE telegram_settings SET autopilot_summary_at = $1")
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                Ok(true)
            }
            Err(error) => {
                tracing::warn!(%error, "Autopilot summary not sent; trying again later");
                Ok(false)
            }
        }
    }
}

async fn mark(
    conn: &mut PgConnection,
    id: i64,
    state: &str,
    error: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE telegram_notifications SET state = $2, error = COALESCE($3, error), \
         sent_at = CASE WHEN $2 = 'sent' THEN $4 ELSE sent_at END WHERE id = $1",
    )
    .bind(id)
    .bind(state)
    .bind(error)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}
