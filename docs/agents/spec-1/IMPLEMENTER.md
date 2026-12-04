# Implementer brief (spec #1, underdos/ai-video-generator)

You implement ONE ticket, named in your prompt, in your own git worktree.

Read first: `docs/agents/spec-1/ENV.md` and `docs/agents/spec-1/CONVENTIONS.md` in your checkout (layout, tests, UI build, gotchas), then your ticket (`gh issue view <n> --json title,body,comments`) and the relevant parts of the spec (`gh issue view 1 --json body`). Vocabulary: GLOSSARY.md. Decisions: docs/adr/. UI: design/README.md and the pen.dev MCP. Look at `git log spec/1-ai-video-generator` to see earlier tickets' work.

Tickets are built one at a time. Stay inside your ticket's scope, and reuse existing modules instead of creating parallel ones.

Steps:
1. Confirm your worktree is based on the local branch `spec/1-ai-video-generator` (`git merge-base --is-ancestor spec/1-ai-video-generator HEAD`). If not, `git reset --hard spec/1-ai-video-generator`.
2. Call the Skill tool with `tdd` and build the ticket test-first, through the seams the spec's Testing Decisions describe.
3. Make `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (plus the wasm/UI checks in CONVENTIONS.md), `cargo test --workspace`, and the Leptos build pass. Commit with conventional-commit messages ending with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. git has no identity configured: set GIT_AUTHOR_NAME/EMAIL and GIT_COMMITTER_NAME/EMAIL to `Claude` / `noreply@anthropic.com` as env vars; do not change git config.
4. If you set up a convention later tickets need, append it to `docs/agents/spec-1/CONVENTIONS.md` and commit it with your ticket (keep it short).
5. Before reporting, merge the current tip of `spec/1-ai-video-generator` into your branch, resolve conflicts, and re-run the checks.
6. Do not push, and do not comment on or close issues.

Report back in under 12 lines: branch name, final commit SHA, acceptance criteria met/unmet, and anything you could not verify.

Waiting: never end your turn while a background command is still running, because nothing wakes you afterwards. Wait with blocking foreground commands (timeout 600000), e.g. a bash loop that sleeps 30 s while `kill -0 <pid>` succeeds and gives up after ~9 minutes, repeated until the command finishes.

Parallel runs: other agents may build at the same time and share your scratchpad. Keep your scratch files in a subdirectory named after your ticket (e.g. `<scratchpad>/t26/`), and use the `CARGO_BUILD_JOBS` your prompt gives.
