# Environment and shared notes for implementing spec #1

These notes live in the repo at `docs/agents/spec-1/`, so every worktree has them. Read them from your own checkout.
Append findings that later tickets need (gotchas, conventions you set up) to `docs/agents/spec-1/CONVENTIONS.md` and commit that with your ticket. It merges through git like code.

## Integration branch
`spec/1-ai-video-generator`, checked out in the primary checkout.
Do NOT commit or check out branches in the primary checkout. Work only in your own worktree.

## Setting up a new server
The first server was Rocky Linux 10 (8 cores, 11 GB RAM). On a fresh machine:

```bash
# C toolchain, OpenSSL headers, Postgres (dnf shown; use apt equivalents on Debian/Ubuntu)
dnf install -y gcc gcc-c++ make pkgconf-pkg-config openssl-devel postgresql-server postgresql xz git
# Rust
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal -c rustfmt,clippy -t wasm32-unknown-unknown
. ~/.cargo/env
cargo install --locked cargo-leptos          # downloads Tailwind v4 CLI, wasm-bindgen, wasm-opt itself
# sccache (optional, shares compiled deps across worktrees): put the binary in ~/.local/bin, then ~/.cargo/config.toml:
#   [build]
#   rustc-wrapper = "/root/.local/bin/sccache"
#   incremental = false
#   [profile.dev]
#   debug = "line-tables-only"
#   [profile.test]
#   debug = "line-tables-only"
# ffmpeg/ffprobe: any recent build on PATH (the first server used the johnvansickle.com static 7.0.2 build)
# Postgres (test-only server)
postgresql-setup --initdb
#   pg_hba.conf: host lines for 127.0.0.1/32 and ::1/128 -> scram-sha-256
#   postgresql.conf: max_connections = 300, synchronous_commit = off
#   Keep fsync ON. fsync=off corrupted the cluster on an unclean reboot.
systemctl enable --now postgresql
sudo -u postgres psql -c "ALTER USER postgres PASSWORD 'postgres';"
```

- Tests use `postgres://postgres:postgres@127.0.0.1:5432` and create a throwaway database per test (`db::testing::TestDb`; see CONVENTIONS.md). If a test fails with "pool timed out", it's load: rerun before debugging.
- `gh` must be authenticated for the repo (`gh auth login`).
- git identity: the first server had none. Commits were made with `GIT_AUTHOR_NAME/EMAIL` and `GIT_COMMITTER_NAME/EMAIL` set to `Claude` / `noreply@anthropic.com`.
- Docker couldn't run on the first server (kernel lacked iptables modules), so the Dockerfile, docker-compose and image scan were never run. If the new server runs Docker, verify them.
- GitHub Actions can't run locally. Validate workflow YAML by reading it, and run the same commands locally.

## UI
UI is built from `design/ai-video-studio.pen` through the pen.dev MCP tools (`mcp__pencil__*`), never from images. Follow `design/README.md` "How to build UI from a ticket". Pass the absolute `file://` URI of your checkout's `.pen` file. Never Read or Grep the `.pen` file directly.

## Tickets and spec
Spec: `gh issue view 1`. Tickets: `gh issue view <n> --json title,body,comments`. Vocabulary: `GLOSSARY.md`. Decisions: `docs/adr/`.
Do not close or comment on issues. The orchestrator does that.

## Disk
Worktree `target/` dirs reach 10–30 GB. Cargo also leaves stale copies under `target/debug/build/<crate>/`: `app` once grew to 35 GB of 800 MB copies. If your `target/` passes ~20 GB, delete `target/debug/build` or the whole `target/`. If `df -h /` shows under 5 GB free, stop and report rather than deleting other worktrees.

## Second server (from 2026-12-04)
Ubuntu 24.04, 4 cores, 7 GB RAM + 8 GB swap file, Docker not installed. Set up with `apt-get install build-essential
pkg-config libssl-dev postgresql ffmpeg fonts-dejavu-core` (ffmpeg 6.1.1, same as CI's apt), rustup as above, the prebuilt
cargo-leptos 0.3.11 binary (same as CI) in `~/.cargo/bin`, sccache 0.20.1 in `~/.local/bin` (cache size 40 GB in
`~/.config/sccache/config`), Postgres 16 with `max_connections = 300` and `synchronous_commit = off`.
With only 4 cores and 7 GB RAM, keep `CARGO_BUILD_JOBS=4` and never run two builds at once.

## Run rules (set by the user, 2026-12-02)
- Run only ONE agent at a time (implementer or merger). Builds are disk-I/O bound, and on the first server parallel builds hit ~70% iowait.
- Right after a ticket branch is merged, remove its worktree (`git worktree remove --force --force`) and delete its branch.
- Builds and tests are slow: a full `cargo test --workspace` can take up to an hour. Run long commands in the background and wait for them. Never report before the checks finish.
