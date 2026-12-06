<img src="assets/icon.svg" width="64" height="64" alt="">

# AI Video Generator

Created in [T3 Code](https://t3.codes).

A self-hosted, single-Operator studio that turns a Niche into finished videos. Spec: issue #1. Vocabulary:
[`GLOSSARY.md`](GLOSSARY.md). Decisions: [`docs/adr/`](docs/adr/). UI design: [`design/README.md`](design/README.md).

For the Operator (in Indonesian): [Panduan Setup](docs/setup.md) installs the studio on a server, and the
[Panduan Pengguna](docs/user-manual.md) explains every page, from the first Niche to a Final Video.

## Layout

One Rust binary, `ai-video-generator`, with two roles: `serve` (web UI, HTTP API) and `work` (Production worker).
With no subcommand it runs both.

| Crate | Purpose |
|---|---|
| `crates/app` | The binary: roles, config, startup, HTTP router |
| `crates/web` | Leptos UI (SSR + hydration), Tailwind v4 styles and design tokens |
| `crates/db` | Postgres pool, migrations, test databases |
| `crates/studio` | Studio application core and Production pipeline |
| `crates/queue` | Postgres job queue and worker |
| `crates/ledger` | Spending ledger |
| `crates/providers` | Provider traits, adapters, stand-ins |
| `crates/compositor` | ffmpeg composition |
| `crates/scheduler` | Schedules and retention jobs |
| `crates/telegram` | Telegram bot |

## Development

Requires Rust (see `rust-toolchain.toml`), [cargo-leptos](https://github.com/leptos-rs/cargo-leptos), Postgres, and
ffmpeg.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432 cargo test --workspace
cargo leptos build --release     # or: cargo leptos watch
DATABASE_URL=postgres://... MASTER_KEY=$(openssl rand -hex 32) target/release/ai-video-generator   # serve + work on :3000
```

The server needs exactly two values: `DATABASE_URL` and `MASTER_KEY` (64 hex characters). The master key encrypts the
provider API keys entered in the UI (ADR-0005); keep it stable and back it up separately from the database. Losing it
loses no data, but every API key must be entered again.

Optional: `DATA_DIR` (default `data`) holds Working Files and Final Videos. A step whose provider fails in a way worth
retrying (timeout, rate limit, outage) is tried again up to `RETRY_MAX_ATTEMPTS` times in all (default 5), the first
retry after `RETRY_BACKOFF_SECONDS` (default 10), doubling up to 10 minutes; then the Production fails and can be retried
from that step. A worker that dies mid-step resumes it once its 10-minute job lease runs out. Working Files are deleted
`WORKING_FILES_RETENTION_DAYS` days (default 14) after the Final Video is made; Final Videos and Publish Kits are kept.
Paid calls per provider run at most `PROVIDER_CONCURRENCY_ANTHROPIC` / `_FAL` (default 4), `_ELEVENLABS` / `_YOUTUBE`
(default 2), `_AZURE` (default 1) at once per process (1–32 each).

Tests create and drop their own throwaway databases on the `TEST_DATABASE_URL` server.

With Docker: `export MASTER_KEY=$(openssl rand -hex 32)`, `docker compose up --build`, then open <http://localhost:3000> (health at `/health`).

## Security checks

The `Security` workflow (`.github/workflows/security.yml`) runs on every PR, every push to `main`, and weekly. Run the
same checks locally:

```sh
cargo deny --locked check                     # advisories, licenses, bans, sources (policy: deny.toml)
gitleaks git --redact .                       # secrets in every commit (config: .gitleaks.toml)
trivy fs --scanners vuln,secret,misconfig --severity HIGH,CRITICAL --exit-code 1 --skip-dirs target .
docker build -t ai-video-generator:scan . && \
  trivy image --severity HIGH,CRITICAL --ignore-unfixed --exit-code 1 ai-video-generator:scan
```

Dependabot (`.github/dependabot.yml`) opens weekly update PRs for Cargo, GitHub Actions, the Dockerfile base images, and
both compose files. Every action is pinned to a commit SHA and every workflow declares `permissions`;
`crates/app/tests/workflows.rs` enforces both.

## Releases and deployment

Merge the release-please PR to cut a release (tag, `CHANGELOG.md`, GitHub Release). The `Release` workflow then pushes the
image to GHCR with SBOMs and provenance and, after the Operator approves the `production` environment, deploys it to the
VPS with an automatic rollback if the health check fails. How it works and the one-time Operator setup:
[`docs/deploy.md`](docs/deploy.md).
