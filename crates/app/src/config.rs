use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use leptos::config::{LeptosOptions, get_configuration};
use providers::keys::ProviderEndpoints;
use studio::MasterKey;

/// Name of the cargo-leptos site; the CSS and WASM bundles are named after it.
const OUTPUT_NAME: &str = "ai-video-generator";

/// AI Video Generator: one binary, two roles.
#[derive(Debug, clap::Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Clone, Copy, clap::Subcommand)]
enum Command {
    /// Serve the web UI and HTTP API.
    Serve,
    /// Run the Production worker.
    Work,
}

impl Cli {
    /// The role to run: `serve`, `work`, or both when no subcommand is given.
    pub fn role(&self) -> Role {
        match self.command {
            None => Role::All,
            Some(Command::Serve) => Role::Serve,
            Some(Command::Work) => Role::Work,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// `serve` and `work` in one process (the default).
    All,
    Serve,
    Work,
}

impl Role {
    pub fn serves(self) -> bool {
        matches!(self, Role::All | Role::Serve)
    }

    pub fn works(self) -> bool {
        matches!(self, Role::All | Role::Work)
    }
}

/// Server configuration. Exactly two values are required: `DATABASE_URL`
/// and `MASTER_KEY` (64 hex characters, e.g. `openssl rand -hex 32`), which
/// encrypts provider API keys (ADR-0005). The Leptos site settings
/// (`LEPTOS_SITE_ADDR`, `LEPTOS_SITE_ROOT`, ...) have defaults and are set
/// by cargo-leptos during development and by the Docker image.
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub master_key: MasterKey,
    /// Where provider APIs are reached; the real ones outside tests.
    pub provider_endpoints: ProviderEndpoints,
    /// Where generated files (Working Files, Final Videos) are kept:
    /// `DATA_DIR`, default `data` in the working directory.
    pub data_dir: PathBuf,
    pub http_addr: SocketAddr,
    pub leptos: LeptosOptions,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL must be set")?;
        let master_key = std::env::var("MASTER_KEY")
            .context("MASTER_KEY must be set (generate one with `openssl rand -hex 32`)")?;
        let master_key = MasterKey::from_hex(&master_key).context("MASTER_KEY is invalid")?;
        let mut leptos = get_configuration(None)
            .context("invalid LEPTOS_* environment")?
            .leptos_options;
        if leptos.output_name.is_empty() {
            leptos.output_name = OUTPUT_NAME.into();
        }
        let data_dir = std::env::var_os("DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("data"));
        Ok(Self {
            database_url,
            master_key,
            provider_endpoints: ProviderEndpoints::production(),
            data_dir,
            http_addr: leptos.site_addr,
            leptos,
        })
    }

    /// Configuration for tests: an ephemeral port on localhost, a fresh
    /// master key, and provider APIs at an address nothing listens on (point
    /// `provider_endpoints` at a mock server to reach one), and a fresh data
    /// directory under the system temp dir.
    pub fn for_tests(database_url: &str) -> Self {
        let http_addr = SocketAddr::from(([127, 0, 0, 1], 0));
        let leptos = LeptosOptions::builder()
            .output_name(OUTPUT_NAME)
            .site_root("target/site")
            .site_addr(http_addr)
            .build();
        Self {
            database_url: database_url.to_owned(),
            master_key: MasterKey::generate(),
            provider_endpoints: ProviderEndpoints::all_at("http://127.0.0.1:9"),
            data_dir: std::env::temp_dir()
                .join(format!("ai-video-generator-{}", uuid::Uuid::new_v4())),
            http_addr,
            leptos,
        }
    }
}
