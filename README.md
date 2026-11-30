<img src="assets/icon.svg" width="64" height="64" alt="">

# AI Video Generator

Created in [T3 Code](https://t3.codes).

A self-hosted, single-Operator studio that turns a Niche into finished videos. Spec: issue #1. Vocabulary:
[`GLOSSARY.md`](GLOSSARY.md). Decisions: [`docs/adr/`](docs/adr/). UI design: [`design/README.md`](design/README.md).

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
DATABASE_URL=postgres://... target/release/ai-video-generator   # serve + work on :3000
```

Tests create and drop their own throwaway databases on the `TEST_DATABASE_URL` server.

With Docker: `docker compose up --build`, then open <http://localhost:3000> (health at `/health`).
