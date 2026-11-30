use std::net::SocketAddr;

use anyhow::Context;
use leptos::config::{LeptosOptions, get_configuration};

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

/// Server configuration. Only `DATABASE_URL` is required; the Leptos site
/// settings (`LEPTOS_SITE_ADDR`, `LEPTOS_SITE_ROOT`, ...) have defaults and
/// are set by cargo-leptos during development and by the Docker image.
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub http_addr: SocketAddr,
    pub leptos: LeptosOptions,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL must be set")?;
        let mut leptos = get_configuration(None)
            .context("invalid LEPTOS_* environment")?
            .leptos_options;
        if leptos.output_name.is_empty() {
            leptos.output_name = OUTPUT_NAME.into();
        }
        Ok(Self {
            database_url,
            http_addr: leptos.site_addr,
            leptos,
        })
    }

    /// Configuration for tests: an ephemeral port on localhost.
    pub fn for_tests(database_url: &str) -> Self {
        let http_addr = SocketAddr::from(([127, 0, 0, 1], 0));
        let leptos = LeptosOptions::builder()
            .output_name(OUTPUT_NAME)
            .site_root("target/site")
            .site_addr(http_addr)
            .build();
        Self {
            database_url: database_url.to_owned(),
            http_addr,
            leptos,
        }
    }
}
