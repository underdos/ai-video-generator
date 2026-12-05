//! The Schedule ticker (part of the `serve` role): asks Studio to start
//! every due Schedule run, twice a minute, and to delete the Working Files
//! whose retention has passed. Studio makes each run happen
//! once (and logs it), so several `serve` processes can tick side by side.

use std::time::Duration;

use studio::Studio;
use tokio::sync::watch;

/// How often the ticker looks for due runs. Runs are on whole minutes.
const TICK: Duration = Duration::from_secs(30);

pub async fn run(studio: Studio, mut shutdown: watch::Receiver<bool>) -> anyhow::Result<()> {
    tracing::info!("Schedule ticker started");
    loop {
        if let Err(error) = studio.run_schedules().await {
            tracing::error!(%error, "running Schedules failed");
        }
        if let Err(error) = studio.delete_expired_working_files().await {
            tracing::error!(%error, "deleting expired Working Files failed");
        }
        tokio::select! {
            () = tokio::time::sleep(TICK) => {}
            _ = shutdown.wait_for(|stop| *stop) => break,
        }
    }
    tracing::info!("Schedule ticker stopped");
    Ok(())
}
