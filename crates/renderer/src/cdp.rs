//! A small Chrome DevTools Protocol client over one WebSocket.
//!
//! It does only what the renderer needs: send a command and await its reply,
//! and hand every event to one receiver. See the crate docs for why this is
//! not `chromiumoxide`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, thiserror::Error)]
pub(crate) enum CdpError {
    #[error("could not connect to Chromium: {0}")]
    Connect(String),
    #[error("Chromium closed the connection")]
    Closed,
    #[error("{method} failed: {message}")]
    Command { method: String, message: String },
}

/// An event from the browser.
#[derive(Debug)]
pub(crate) struct Event {
    pub method: String,
    pub params: Value,
    pub session_id: Option<String>,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

#[derive(Clone)]
pub(crate) struct Cdp {
    outgoing: mpsc::UnboundedSender<String>,
    pending: Pending,
    next_id: Arc<AtomicU64>,
}

impl Cdp {
    pub(crate) async fn connect(
        url: &str,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Event>), CdpError> {
        let (socket, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| CdpError::Connect(e.to_string()))?;
        let (mut sink, mut stream) = socket.split();
        let (outgoing, mut queue) = mpsc::unbounded_channel::<String>();
        let (events, event_rx) = mpsc::unbounded_channel();
        let pending: Pending = Arc::default();

        tokio::spawn(async move {
            while let Some(text) = queue.recv().await {
                if sink.send(Message::text(text)).await.is_err() {
                    break;
                }
            }
        });
        let waiting = pending.clone();
        tokio::spawn(async move {
            while let Some(Ok(message)) = stream.next().await {
                let Message::Text(text) = message else {
                    continue;
                };
                let Ok(value) = serde_json::from_str::<Value>(text.as_str()) else {
                    continue;
                };
                if let Some(id) = value.get("id").and_then(Value::as_u64) {
                    let reply = match value.get("error") {
                        Some(error) => Err(error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown error")
                            .to_string()),
                        None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    if let Some(sender) = waiting.lock().unwrap().remove(&id) {
                        let _ = sender.send(reply);
                    }
                } else if let Some(method) = value.get("method").and_then(Value::as_str) {
                    let _ = events.send(Event {
                        method: method.to_string(),
                        params: value.get("params").cloned().unwrap_or(Value::Null),
                        session_id: value
                            .get("sessionId")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    });
                }
            }
            // The socket is gone: dropping the senders wakes every waiter.
            waiting.lock().unwrap().clear();
        });
        Ok((
            Self {
                outgoing,
                pending,
                next_id: Arc::default(),
            },
            event_rx,
        ))
    }

    /// Runs `method` (in `session`, when given) and returns its `result`.
    pub(crate) async fn call(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value, CdpError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (reply_tx, reply_rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, reply_tx);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        if self.outgoing.send(message.to_string()).is_err() {
            return Err(CdpError::Closed);
        }
        match reply_rx.await {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(message)) => Err(CdpError::Command {
                method: method.to_string(),
                message,
            }),
            Err(_) => Err(CdpError::Closed),
        }
    }
}
