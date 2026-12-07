use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use leptos::config::{LeptosOptions, get_configuration};
use providers::keys::ProviderEndpoints;
use studio::{DEFAULT_WORKING_FILES_RETENTION, MasterKey, ProviderConcurrency, RetryPolicy};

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
    /// Forgotten password: delete the Operator password and every session,
    /// so the setup wizard at /setup asks for a new one. Needs only
    /// DATABASE_URL.
    ResetPassword {
        /// Don't ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// What the binary was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Run a role until stopped.
    Run(Role),
    /// Run the `reset-password` command once and exit.
    ResetPassword { yes: bool },
}

impl Cli {
    /// The action asked for: a role (`serve`, `work`, or both when no
    /// subcommand is given) or a one-off command.
    pub fn action(&self) -> Action {
        match self.command {
            None => Action::Run(Role::All),
            Some(Command::Serve) => Action::Run(Role::Serve),
            Some(Command::Work) => Action::Run(Role::Work),
            Some(Command::ResetPassword { yes }) => Action::ResetPassword { yes },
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
    /// How a step that failed in a way worth retrying is tried again:
    /// `RETRY_MAX_ATTEMPTS` (default 5) attempts in all, the first retry
    /// after `RETRY_BACKOFF_SECONDS` (default 10), doubling up to 10 minutes.
    pub retry_policy: RetryPolicy,
    /// How long Working Files are kept after the Final Video is made:
    /// `WORKING_FILES_RETENTION_DAYS` (1-365, default 14). The Final Video
    /// and Publish Kit are kept forever.
    pub working_files_retention: time::Duration,
    /// How many paid calls to each provider run at once per process:
    /// `PROVIDER_CONCURRENCY_ANTHROPIC`, `_FAL`, `_GOOGLE`, `_RUNWARE`,
    /// `_ELEVENLABS`, `_YOUTUBE`, `_AZURE` (1-32 each; defaults in [`ProviderConcurrency::default`]).
    pub provider_concurrency: ProviderConcurrency,
    /// The Claude Code CLI for the subscription backend (ADR-0007):
    /// `CLAUDE_BIN`, default `claude` on `PATH`.
    pub claude_bin: PathBuf,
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
        let retry_policy = retry_policy(
            std::env::var("RETRY_MAX_ATTEMPTS").ok().as_deref(),
            std::env::var("RETRY_BACKOFF_SECONDS").ok().as_deref(),
        )?;
        let working_files_retention = working_files_retention(
            std::env::var("WORKING_FILES_RETENTION_DAYS")
                .ok()
                .as_deref(),
        )?;
        let provider_concurrency = provider_concurrency(|name| std::env::var(name).ok())?;
        let claude_bin = std::env::var_os("CLAUDE_BIN")
            .filter(|bin| !bin.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("claude"));
        Ok(Self {
            database_url,
            master_key,
            provider_endpoints: ProviderEndpoints::production(),
            data_dir,
            retry_policy,
            working_files_retention,
            provider_concurrency,
            claude_bin,
            http_addr: leptos.site_addr,
            leptos,
        })
    }

    /// Configuration for tests: an ephemeral port on localhost, a fresh
    /// master key, and provider APIs at an address nothing listens on (point
    /// `provider_endpoints` at a mock server to reach one), no Claude Code
    /// CLI, and a fresh data directory under the system temp dir.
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
            retry_policy: RetryPolicy::default(),
            working_files_retention: DEFAULT_WORKING_FILES_RETENTION,
            provider_concurrency: ProviderConcurrency::default(),
            // Nothing is installed there: tests never reach a real CLI.
            claude_bin: PathBuf::from("/nonexistent/claude"),
            http_addr,
            leptos,
        }
    }
}

/// The retry policy from `RETRY_MAX_ATTEMPTS` (1–20) and
/// `RETRY_BACKOFF_SECONDS` (1–600), each defaulting when unset.
pub fn retry_policy(
    max_attempts: Option<&str>,
    backoff_seconds: Option<&str>,
) -> anyhow::Result<RetryPolicy> {
    let mut policy = RetryPolicy::default();
    if let Some(value) = max_attempts {
        policy.max_attempts = value
            .trim()
            .parse()
            .ok()
            .filter(|attempts| (1..=20).contains(attempts))
            .context("RETRY_MAX_ATTEMPTS must be a whole number from 1 to 20")?;
    }
    if let Some(value) = backoff_seconds {
        let seconds: u64 = value
            .trim()
            .parse()
            .ok()
            .filter(|seconds| (1..=600).contains(seconds))
            .context("RETRY_BACKOFF_SECONDS must be a whole number from 1 to 600")?;
        policy.first_backoff = std::time::Duration::from_secs(seconds);
    }
    Ok(policy)
}

/// The Working Files retention from `WORKING_FILES_RETENTION_DAYS` (1-365),
/// 14 days when unset.
pub fn working_files_retention(days: Option<&str>) -> anyhow::Result<time::Duration> {
    let Some(days) = days else {
        return Ok(DEFAULT_WORKING_FILES_RETENTION);
    };
    let days: i64 = days
        .trim()
        .parse()
        .ok()
        .filter(|days| (1..=365).contains(days))
        .context("WORKING_FILES_RETENTION_DAYS must be a whole number from 1 to 365")?;
    Ok(time::Duration::days(days))
}

/// The per-provider concurrency limits from `PROVIDER_CONCURRENCY_<NAME>`
/// (read through `var`), each 1-32 and defaulting when unset.
pub fn provider_concurrency(
    var: impl Fn(&str) -> Option<String>,
) -> anyhow::Result<ProviderConcurrency> {
    let mut limits = ProviderConcurrency::default();
    for (name, limit) in [
        ("PROVIDER_CONCURRENCY_ANTHROPIC", &mut limits.anthropic),
        ("PROVIDER_CONCURRENCY_FAL", &mut limits.fal),
        ("PROVIDER_CONCURRENCY_GOOGLE", &mut limits.google),
        ("PROVIDER_CONCURRENCY_RUNWARE", &mut limits.runware),
        ("PROVIDER_CONCURRENCY_ELEVENLABS", &mut limits.elevenlabs),
        ("PROVIDER_CONCURRENCY_YOUTUBE", &mut limits.youtube),
        ("PROVIDER_CONCURRENCY_AZURE", &mut limits.azure),
    ] {
        if let Some(value) = var(name) {
            *limit = value
                .trim()
                .parse()
                .ok()
                .filter(|n| (1..=32).contains(n))
                .with_context(|| format!("{name} must be a whole number from 1 to 32"))?;
        }
    }
    Ok(limits)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_retry_limit_and_backoff_are_configurable() {
        assert_eq!(retry_policy(None, None).unwrap(), RetryPolicy::default());
        let policy = retry_policy(Some("3"), Some("30")).unwrap();
        assert_eq!(policy.max_attempts, 3);
        assert_eq!(policy.first_backoff, Duration::from_secs(30));
        assert!(retry_policy(Some("0"), None).is_err());
        assert!(retry_policy(Some("lima"), None).is_err());
        assert!(retry_policy(None, Some("601")).is_err());
    }

    #[test]
    fn provider_concurrency_limits_are_configurable_per_provider() {
        assert_eq!(
            provider_concurrency(|_| None).unwrap(),
            ProviderConcurrency::default()
        );
        let limits = provider_concurrency(|name| {
            (name == "PROVIDER_CONCURRENCY_ELEVENLABS").then(|| "1".to_owned())
        })
        .unwrap();
        assert_eq!(limits.elevenlabs, 1);
        assert_eq!(limits.fal, ProviderConcurrency::default().fal);
        assert_eq!(ProviderConcurrency::default().runware, 2);
        let limits = provider_concurrency(|name| {
            (name == "PROVIDER_CONCURRENCY_RUNWARE").then(|| "3".to_owned())
        })
        .unwrap();
        assert_eq!(limits.runware, 3);
        assert!(provider_concurrency(|_| Some("0".into())).is_err());
        assert!(provider_concurrency(|_| Some("banyak".into())).is_err());
    }

    #[test]
    fn the_working_files_retention_is_configurable() {
        assert_eq!(
            working_files_retention(None).unwrap(),
            time::Duration::days(14)
        );
        assert_eq!(
            working_files_retention(Some("30")).unwrap(),
            time::Duration::days(30)
        );
        assert!(working_files_retention(Some("0")).is_err());
        assert!(working_files_retention(Some("dua")).is_err());
        assert!(working_files_retention(Some("366")).is_err());
    }
}
