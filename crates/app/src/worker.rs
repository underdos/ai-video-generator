//! The `work` role. The job queue (crate `queue`) plugs in here; until then
//! the worker only holds its place in the process lifecycle.

use db::PgPool;
use tokio::sync::watch;

pub async fn run(_pool: PgPool, mut shutdown: watch::Receiver<bool>) -> anyhow::Result<()> {
    tracing::info!("work role started");
    let _ = shutdown.wait_for(|stop| *stop).await;
    tracing::info!("work role stopped");
    Ok(())
}
