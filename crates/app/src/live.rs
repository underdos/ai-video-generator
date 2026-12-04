//! Live progress (US 91): one `LISTEN` on Studio's Production updates feeds
//! every open page through Server-Sent Events at [`web::live::LIVE_PATH`].
//!
//! Each event is `event: production` with the ids of the Productions that
//! changed, comma separated. Changes arriving close together are sent as
//! one event, so a busy step does not make pages reload many times a
//! second.

use std::collections::BTreeSet;
use std::convert::Infallible;
use std::time::Duration;

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::Stream;
use studio::Studio;
use tokio::sync::{broadcast, watch};

/// How long to gather changes before sending them as one event.
const COALESCE: Duration = Duration::from_millis(300);

/// How long to wait before listening again after the database went away.
const RECONNECT: Duration = Duration::from_secs(5);

/// Production changes, shared by every open page.
#[derive(Clone)]
pub struct Live {
    changes: broadcast::Sender<i64>,
    shutdown: watch::Receiver<bool>,
}

impl Live {
    pub fn new(shutdown: watch::Receiver<bool>) -> Self {
        Self {
            changes: broadcast::channel(256).0,
            shutdown,
        }
    }

    /// Relays Studio's Production updates to the open pages until shutdown.
    pub async fn relay(self, studio: Studio) -> anyhow::Result<()> {
        let mut shutdown = self.shutdown.clone();
        loop {
            match studio.production_updates().await {
                Ok(mut updates) => loop {
                    tokio::select! {
                        update = updates.next() => match update {
                            Ok(id) => {
                                // No open page is not an error.
                                let _ = self.changes.send(id.get());
                            }
                            Err(error) => {
                                tracing::warn!(%error, "lost Production updates; listening again");
                                break;
                            }
                        },
                        _ = shutdown.wait_for(|stop| *stop) => return Ok(()),
                    }
                },
                Err(error) => tracing::warn!(%error, "cannot listen for Production updates"),
            }
            tokio::select! {
                () = tokio::time::sleep(RECONNECT) => {}
                _ = shutdown.wait_for(|stop| *stop) => return Ok(()),
            }
        }
    }
}

/// `GET /api/produksi/live`: Production changes as Server-Sent Events. The
/// stream ends when the server shuts down.
pub async fn events(
    State(live): State<Live>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let state = (live.changes.subscribe(), live.shutdown.clone());
    let stream = futures_util::stream::unfold(state, |(mut changes, mut shutdown)| async move {
        let mut ids = BTreeSet::new();
        // Wait for the first change, then gather the ones right behind it.
        while ids.is_empty() {
            tokio::select! {
                change = changes.recv() => match change {
                    Ok(id) => {
                        ids.insert(id);
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return None,
                },
                _ = shutdown.wait_for(|stop| *stop) => return None,
            }
        }
        let gathering = tokio::time::sleep(COALESCE);
        tokio::pin!(gathering);
        loop {
            tokio::select! {
                change = changes.recv() => match change {
                    Ok(id) => {
                        ids.insert(id);
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                () = &mut gathering => break,
            }
        }
        let data = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let event = Event::default().event(web::live::EVENT).data(data);
        Some((Ok(event), (changes, shutdown)))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}
