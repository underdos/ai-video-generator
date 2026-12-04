//! Seam 2: the Telegram Bot API adapter (spec #1, US 87–90) against a local
//! mock HTTP server serving recorded responses: checking a bot token on
//! save, sending a message with inline buttons, reading updates (text
//! messages and button presses), answering a press, and which failures are
//! worth retrying.

use std::sync::Arc;
use std::time::Duration;

use providers::keys::{HttpKeyValidator, KeyCheck, KeyValidator, ProviderEndpoints};
use providers::telegram::{
    BotInfo, Button, Chat, HttpTelegram, Message, TelegramApi, Update, UpdateEvent,
};
use providers::{BoxFuture, KeyStore, Provider, ProviderError};
use serde_json::json;
use wiremock::matchers::{body_json, body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "7123456789:AAHk3vQx-0123456789abcdefGHIJKLmnoP";
const CHAT: i64 = 51_234_567;

/// The Operator's saved keys: a Telegram bot token, or none.
struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = (provider == Provider::Telegram)
            .then_some(self.0)
            .flatten()
            .map(str::to_owned);
        Box::pin(std::future::ready(Ok(key)))
    }
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn telegram(server: &MockServer) -> HttpTelegram {
    HttpTelegram::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(Some(TOKEN))),
    )
}

fn method_path(name: &str) -> String {
    format!("/bot{TOKEN}/{name}")
}

fn story_gate_message() -> Message {
    Message {
        title: "✋ Story Gate menunggu".into(),
        lines: vec!["Horor Urban Legend".into()],
        buttons: vec![
            vec![
                Button::Action {
                    label: "✓ Setujui".into(),
                    data: "sa:12".into(),
                },
                Button::Action {
                    label: "Minta revisi".into(),
                    data: "sv:12".into(),
                },
            ],
            vec![
                Button::Action {
                    label: "Tolak".into(),
                    data: "sr:12".into(),
                },
                Button::Link {
                    label: "Buka di web ↗".into(),
                    url: "https://studio.example.com/produksi/12/story".into(),
                },
            ],
        ],
    }
}

#[tokio::test]
async fn a_bot_token_is_valid_when_telegram_knows_the_bot() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(method_path("getMe")))
        .respond_with(recorded(
            200,
            include_str!("recorded/telegram/get_me_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let result = HttpKeyValidator::new(ProviderEndpoints::all_at(&server.uri()))
        .check(Provider::Telegram, TOKEN)
        .await;

    assert_eq!(
        result,
        KeyCheck::Valid {
            quota_used_percent: None
        }
    );
}

#[tokio::test]
async fn a_refused_bot_token_carries_telegrams_reason_without_the_token() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(method_path("getMe")))
        .respond_with(recorded(
            401,
            include_str!("recorded/telegram/unauthorized.json"),
        ))
        .mount(&server)
        .await;

    let result = HttpKeyValidator::new(ProviderEndpoints::all_at(&server.uri()))
        .check(Provider::Telegram, TOKEN)
        .await;

    assert_eq!(
        result,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: Unauthorized".into()
        }
    );
}

#[tokio::test]
async fn the_bot_tells_who_it_is() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(method_path("getMe")))
        .respond_with(recorded(
            200,
            include_str!("recorded/telegram/get_me_ok.json"),
        ))
        .mount(&server)
        .await;

    let bot = telegram(&server).bot_info().await.unwrap();

    assert_eq!(
        bot,
        BotInfo {
            id: 7_123_456_789,
            username: "studio_operator_bot".into()
        }
    );
}

#[tokio::test]
async fn a_message_goes_out_with_a_bold_title_and_inline_buttons() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(method_path("sendMessage")))
        .and(body_json(json!({
            "chat_id": CHAT,
            "text": "✋ Story Gate menunggu\nHoror Urban Legend",
            "link_preview_options": { "is_disabled": true },
            // UTF-16 code units: the emoji and its trailing text.
            "entities": [{ "type": "bold", "offset": 0, "length": 21 }],
            "reply_markup": { "inline_keyboard": [
                [
                    { "text": "✓ Setujui", "callback_data": "sa:12" },
                    { "text": "Minta revisi", "callback_data": "sv:12" },
                ],
                [
                    { "text": "Tolak", "callback_data": "sr:12" },
                    { "text": "Buka di web ↗", "url": "https://studio.example.com/produksi/12/story" },
                ],
            ]},
        })))
        .respond_with(recorded(200, include_str!("recorded/telegram/send_message_ok.json")))
        .expect(1)
        .mount(&server)
        .await;

    let id = telegram(&server)
        .send(CHAT, &story_gate_message())
        .await
        .unwrap();

    assert_eq!(id, 412);
}

#[tokio::test]
async fn updates_are_long_polled_and_parsed_into_texts_and_button_presses() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(method_path("getUpdates")))
        .and(body_json(json!({
            "offset": 830_001,
            "timeout": 25,
            "allowed_updates": ["message", "callback_query"],
        })))
        .respond_with(recorded(
            200,
            include_str!("recorded/telegram/get_updates_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let updates = telegram(&server)
        .updates(Some(830_001), Duration::from_secs(25))
        .await
        .unwrap();

    let operator = Chat {
        id: CHAT,
        private: true,
        name: "Rina Operator".into(),
    };
    assert_eq!(
        updates,
        vec![
            Update {
                id: 830_001,
                event: UpdateEvent::Text {
                    chat: operator.clone(),
                    text: "/start".into()
                },
            },
            Update {
                id: 830_002,
                event: UpdateEvent::ButtonPressed {
                    callback: "4387310925301234567".into(),
                    chat: operator,
                    message: 412,
                    data: "sa:12".into(),
                },
            },
            Update {
                id: 830_003,
                event: UpdateEvent::Text {
                    chat: Chat {
                        id: -100_123_456_789,
                        private: false,
                        name: "Grup Kreator".into()
                    },
                    text: "halo bot".into()
                },
            },
            Update {
                id: 830_004,
                event: UpdateEvent::Other,
            },
        ]
    );
}

#[tokio::test]
async fn a_button_press_is_answered_and_its_buttons_removed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(method_path("answerCallbackQuery")))
        .and(body_json(json!({
            "callback_query_id": "4387310925301234567",
            "text": "Story disetujui",
        })))
        .respond_with(recorded(
            200,
            include_str!("recorded/telegram/true_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(method_path("editMessageReplyMarkup")))
        .and(body_partial_json(json!({
            "chat_id": CHAT,
            "message_id": 412,
            "reply_markup": { "inline_keyboard": [] },
        })))
        .respond_with(recorded(
            200,
            include_str!("recorded/telegram/edit_markup_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let telegram = telegram(&server);

    telegram
        .answer_button("4387310925301234567", "Story disetujui")
        .await
        .unwrap();
    telegram.remove_buttons(CHAT, 412).await.unwrap();
}

async fn send_failure(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(method_path("sendMessage")))
        .respond_with(recorded(status, body))
        .mount(&server)
        .await;
    telegram(&server)
        .send(CHAT, &story_gate_message())
        .await
        .unwrap_err()
}

#[tokio::test]
async fn a_rate_limit_is_worth_retrying() {
    let error = send_failure(
        429,
        include_str!("recorded/telegram/too_many_requests.json"),
    )
    .await;

    assert!(error.retryable);
    assert!(error.message.contains("429"), "{}", error.message);
}

#[tokio::test]
async fn another_poller_is_worth_retrying() {
    let error = send_failure(409, include_str!("recorded/telegram/conflict.json")).await;

    assert!(error.retryable);
}

#[tokio::test]
async fn an_outage_is_worth_retrying() {
    let error = send_failure(502, "<html>Bad Gateway</html>").await;

    assert!(error.retryable);
}

#[tokio::test]
async fn a_bot_the_operator_blocked_is_not_worth_retrying() {
    let error = send_failure(403, include_str!("recorded/telegram/blocked.json")).await;

    assert!(!error.retryable);
    assert!(error.message.contains("blocked"), "{}", error.message);
    assert!(!error.message.contains(TOKEN));
}

#[tokio::test]
async fn a_refused_token_is_not_worth_retrying() {
    let error = send_failure(401, include_str!("recorded/telegram/unauthorized.json")).await;

    assert!(!error.retryable);
}

#[tokio::test]
async fn without_a_saved_token_nothing_is_sent() {
    let server = MockServer::start().await;
    let telegram = HttpTelegram::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(None)),
    );

    let error = telegram
        .send(CHAT, &story_gate_message())
        .await
        .unwrap_err();

    assert!(!error.retryable);
    assert!(
        server
            .received_requests()
            .await
            .unwrap_or_default()
            .is_empty()
    );
}
