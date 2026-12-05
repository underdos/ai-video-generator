//! The `work` role: a few loops that run queued jobs through Studio. They
//! wake on `LISTEN jobs` (a new job was enqueued) and also poll, so jobs due
//! after a backoff and jobs whose lease ran out are picked up too.

use std::sync::Arc;
use std::time::Duration;

use db::PgPool;
use sqlx::postgres::PgListener;
use studio::Studio;
use tokio::sync::{Notify, watch};
use tokio::task::JoinSet;

/// Jobs run at the same time by one worker process.
const CONCURRENCY: usize = 4;

/// How often an idle loop looks for due jobs without being woken.
const POLL: Duration = Duration::from_secs(2);

pub async fn run(
    pool: PgPool,
    studio: Studio,
    mut shutdown: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    tracing::info!(concurrency = CONCURRENCY, "work role started");
    let wake = Arc::new(Notify::new());
    let mut loops = JoinSet::new();
    loops.spawn(listen(pool, wake.clone(), shutdown.clone()));
    for _ in 0..CONCURRENCY {
        loops.spawn(work(studio.clone(), wake.clone(), shutdown.clone()));
    }
    let _ = shutdown.wait_for(|stop| *stop).await;
    while loops.join_next().await.is_some() {}
    tracing::info!("work role stopped");
    Ok(())
}

async fn work(studio: Studio, wake: Arc<Notify>, mut shutdown: watch::Receiver<bool>) {
    loop {
        if *shutdown.borrow() {
            return;
        }
        // A job that is already running finishes before shutdown completes.
        match studio.work_once().await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => tracing::error!(%error, "running a job failed"),
        }
        tokio::select! {
            () = wake.notified() => {}
            () = tokio::time::sleep(POLL) => {}
            _ = shutdown.changed() => {}
        }
    }
}

async fn listen(pool: PgPool, wake: Arc<Notify>, mut shutdown: watch::Receiver<bool>) {
    loop {
        let mut listener = match PgListener::connect_with(&pool).await {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(%error, "cannot listen for new jobs; polling only");
                tokio::select! {
                    () = tokio::time::sleep(POLL * 5) => continue,
                    _ = shutdown.changed() => return,
                }
            }
        };
        if let Err(error) = listener.listen(queue::CHANNEL).await {
            tracing::warn!(%error, "cannot listen for new jobs; polling only");
        }
        loop {
            tokio::select! {
                notification = listener.recv() => match notification {
                    Ok(_) => wake.notify_waiters(),
                    Err(error) => {
                        tracing::warn!(%error, "job listener disconnected; reconnecting");
                        break;
                    }
                },
                _ = shutdown.changed() => return,
            }
        }
    }
}
