//! The single binary's wiring: configuration, roles, and startup.
//!
//! One binary runs two roles (spec #1, "Process shape"):
//! - `serve`: web UI, HTTP API, the ticker (Schedules, Working Files
//!   cleanup), and the Telegram bot,
//! - `work`: the Production worker.
//!
//! With no subcommand both roles run in one process. Every role connects to
//! Postgres and applies pending migrations before doing anything else.

mod access;
mod config;
mod http;
mod live;
pub mod reset_password;
mod scene_assets;
mod ticker;
mod worker;

use std::net::SocketAddr;
use std::sync::Arc;

use providers::Providers;
use providers::alignment::ElevenLabsAligner;
use providers::claude::{ClaudeBackends, ClaudeCli};
use providers::image::{FalImages, GoogleImages, ImageRouter, RunwareImages};
use providers::keys::HttpKeyValidator;
use providers::language_models::LanguageModels;
use providers::media_model::MediaProvider;
use providers::music::ElevenLabsMusic;
use providers::research::youtube::YouTubeTrends;
use providers::sound_effects::ElevenLabsSoundEffects;
use providers::speech::{AzureSpeech, ElevenLabsSpeech};
use providers::telegram::HttpTelegram;
use providers::video::{FalVideo, GoogleVideo, RunwareVideo, VideoRouter};
use providers::voices::{AzureVoiceCatalog, HttpVoiceCatalog};
use studio::{AssetStore, Studio};
use tokio::sync::watch;
use tokio::task::JoinSet;

pub use config::{Action, Cli, Config, Role};

/// A started app. Drop it or call [`Running::shutdown`] to stop it.
pub struct Running {
    http_addr: Option<SocketAddr>,
    shutdown: watch::Sender<bool>,
    tasks: JoinSet<anyhow::Result<()>>,
}

impl Running {
    /// The bound HTTP address, if this role serves HTTP.
    pub fn http_addr(&self) -> Option<SocketAddr> {
        self.http_addr
    }

    /// Waits until any role stops on its own (an error) or `signal` fires,
    /// then shuts everything down gracefully.
    pub async fn run_until(mut self, signal: impl Future<Output = ()>) -> anyhow::Result<()> {
        let early_exit = tokio::select! {
            () = signal => None,
            Some(result) = self.tasks.join_next() => Some(result),
        };
        let _ = self.shutdown.send(true);
        while let Some(result) = self.tasks.join_next().await {
            result??;
        }
        match early_exit {
            Some(result) => {
                result??;
                anyhow::bail!("a role stopped unexpectedly")
            }
            None => Ok(()),
        }
    }

    /// Stops every role and waits for them to finish.
    pub async fn shutdown(self) {
        let _ = self.run_until(std::future::ready(())).await;
    }
}

/// Connects to Postgres, applies migrations, and starts `role`.
pub async fn start(config: Config, role: Role) -> anyhow::Result<Running> {
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;

    let (shutdown, shutdown_rx) = watch::channel(false);
    let mut tasks = JoinSet::new();
    let mut http_addr = None;
    let studio = Studio::new(pool.clone())
        .with_master_key(config.master_key.clone())
        .with_key_validator(HttpKeyValidator::new(config.provider_endpoints.clone()))
        .with_voice_catalog(HttpVoiceCatalog::new(&config.provider_endpoints.elevenlabs))
        .with_azure_voice_catalog(AzureVoiceCatalog::new(
            &config.provider_endpoints.azure_speech,
        ))
        .with_assets(AssetStore::new(&config.data_dir))
        .with_retry_policy(config.retry_policy)
        .with_working_files_retention(config.working_files_retention)
        .with_provider_concurrency(config.provider_concurrency);
    // Claude goes through the Operator's subscription CLI or the API key,
    // whichever Settings → Claude names (ADR-0007).
    let claude_cli = ClaudeCli::new(&config.claude_bin, studio.key_store());
    let studio = studio.with_claude_token_checker(Arc::new(claude_cli.clone()));
    let claude = ClaudeBackends::new(&config.provider_endpoints, studio.key_store(), claude_cli);
    // Penulisan and Quality Check go to Claude or the active LLM Custom
    // account, as Settings → Claude & LLM names; Riset always to Claude
    // (ADR-0008).
    let language_models = Arc::new(LanguageModels::on_claude(
        studio.key_store(),
        claude.clone(),
    ));
    // Real adapters plug in per capability here, built with
    // `studio.key_store()` and `config.provider_endpoints`.
    let real_providers = Providers {
        speech: Arc::new(ElevenLabsSpeech::new(
            &config.provider_endpoints.elevenlabs,
            studio.key_store(),
        )),
        azure_speech: Arc::new(AzureSpeech::new(
            &config.provider_endpoints.azure_speech,
            studio.key_store(),
        )),
        writer: language_models.clone(),
        images: Arc::new(
            ImageRouter::new()
                .with(
                    MediaProvider::Fal,
                    Arc::new(FalImages::new(
                        &config.provider_endpoints,
                        studio.key_store(),
                    )),
                )
                .with(
                    MediaProvider::Google,
                    Arc::new(GoogleImages::new(
                        &config.provider_endpoints,
                        studio.key_store(),
                    )),
                )
                .with(
                    MediaProvider::Runware,
                    Arc::new(RunwareImages::new(
                        &config.provider_endpoints,
                        studio.key_store(),
                    )),
                ),
        ),
        video: Arc::new(
            VideoRouter::new()
                .with(
                    MediaProvider::Fal,
                    Arc::new(FalVideo::new(
                        &config.provider_endpoints,
                        studio.key_store(),
                    )),
                )
                .with(
                    MediaProvider::Google,
                    Arc::new(GoogleVideo::new(
                        &config.provider_endpoints,
                        studio.key_store(),
                    )),
                )
                .with(
                    MediaProvider::Runware,
                    Arc::new(RunwareVideo::new(
                        &config.provider_endpoints,
                        studio.key_store(),
                    )),
                ),
        ),
        quality: language_models,
        music: Arc::new(ElevenLabsMusic::new(
            &config.provider_endpoints.elevenlabs,
            studio.key_store(),
        )),
        sound_effects: Arc::new(ElevenLabsSoundEffects::new(
            &config.provider_endpoints.elevenlabs,
            studio.key_store(),
        )),
        aligner: Arc::new(ElevenLabsAligner::new(
            &config.provider_endpoints.elevenlabs,
            studio.key_store(),
        )),
        trends: vec![
            Arc::new(claude),
            Arc::new(YouTubeTrends::new(
                &config.provider_endpoints,
                studio.key_store(),
            )),
        ],
    };
    let telegram = Arc::new(HttpTelegram::new(
        &config.provider_endpoints,
        studio.key_store(),
    ));
    let studio = studio
        .with_providers(real_providers)
        .with_telegram(telegram);

    if role.serves() {
        let listener = tokio::net::TcpListener::bind(config.http_addr).await?;
        http_addr = Some(listener.local_addr()?);
        tracing::info!(addr = %listener.local_addr()?, "serve role listening");
        let live = live::Live::new(shutdown_rx.clone());
        tasks.spawn(live.clone().relay(studio.clone()));
        tasks.spawn(ticker::run(studio.clone(), shutdown_rx.clone()));
        let (bot_studio, bot_shutdown) = (studio.clone(), shutdown_rx.clone());
        tasks.spawn(async move {
            telegram::run(bot_studio, bot_shutdown).await;
            Ok(())
        });
        let router = http::router(pool.clone(), studio.clone(), live, config.leptos.clone());
        let mut stop = shutdown_rx.clone();
        tasks.spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = stop.wait_for(|stop| *stop).await;
                })
                .await?;
            Ok(())
        });
    }

    if role.works() {
        tasks.spawn(worker::run(
            pool.clone(),
            studio.clone(),
            shutdown_rx.clone(),
        ));
    }

    Ok(Running {
        http_addr,
        shutdown,
        tasks,
    })
}
