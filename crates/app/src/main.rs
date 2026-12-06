use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = app::Cli::parse();
    let logs = tracing_subscriber::fmt().with_env_filter(
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
    );

    match cli.action() {
        app::Action::Run(role) => {
            logs.init();
            let config = app::Config::from_env()?;
            app::start(config, role)
                .await?
                .run_until(shutdown_signal())
                .await
        }
        app::Action::ResetPassword { yes } => {
            // Logs go to stderr so stdout is only what the Operator reads.
            logs.with_writer(std::io::stderr).init();
            let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL must be set")?;
            app::reset_password::run(
                &database_url,
                yes,
                std::io::stdin().lock(),
                std::io::stdout(),
            )
            .await
        }
    }
}

/// Resolves on Ctrl-C or SIGTERM (what `docker stop` sends).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutting down");
}
