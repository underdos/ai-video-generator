# Implementer brief (spec #75, underdos/ai-video-generator)

You implement ONE ticket, named in your prompt, in your own git worktree.

Read these first:
- `docs/agents/spec-1/ENV.md` and `docs/agents/spec-1/CONVENTIONS.md` in your checkout. They cover the server, the layout, tests, the UI build and gotchas, and still apply.
- Your ticket: `gh issue view <n> --json title,body,comments`.
- The relevant parts of the spec: `gh issue view 75 --json body`.
- `docs/adr/0009-coded-scenes-rendered-by-headless-chromium.md`, which holds the scene contract, the isolation rules and the prototype's numbers.

Vocabulary is in GLOSSARY.md (Coded Scene, Scene Brief, Scene Kit, Coded Look, Title Card) and decisions are in docs/adr/. For UI, read design/README.md (Slice 9) and use the pen.dev MCP with your checkout's absolute `file://` URI. Read the node IDs your ticket lists live; never work from images. Run `git log spec/5-coded-scenes` to see earlier tickets' work.

The prototype is on branch `prototype/coded-scene` (`prototypes/coded-scene/`): `render.mjs` (CDP render loop), `gen.mjs` (the `claude -p` call), `gen/s1/scene.html` (a Claude-written Scene) and `RESULTS.md`. Read it with `git show prototype/coded-scene:<path>`. It is throwaway: port the decisions, not the code.

Stay inside your ticket's scope. Reuse existing modules instead of creating parallel ones.

Steps:
1. Confirm your worktree is based on the local branch `spec/5-coded-scenes`: `git merge-base --is-ancestor spec/5-coded-scenes HEAD`. If it isn't, run `git reset --hard spec/5-coded-scenes`.
2. Call the Skill tool with `tdd` and build the ticket test-first, through the seams in the spec's Testing Decisions. Chromium is a real test dependency, like ffmpeg. #76 documents how it is installed; use `CHROME_BIN`.
3. Make these pass:
   - `cargo fmt --check`;
   - `cargo clippy --all-targets -- -D warnings`, plus the wasm/UI clippy in CONVENTIONS.md;
   - the tests of every crate you touched (see "Parallel runs" below);
   - the Leptos build.

   Commit with conventional-commit messages ending with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. git has no identity configured, so set `GIT_AUTHOR_NAME`/`GIT_AUTHOR_EMAIL` and `GIT_COMMITTER_NAME`/`GIT_COMMITTER_EMAIL` to `Claude` / `noreply@anthropic.com` as env vars. Don't change git config.
4. New migrations take the next free number in `crates/db/migrations/`. Another ticket running in parallel may take the same number; the merger renumbers.
5. If you set up a convention later tickets need, append it to `docs/agents/spec-1/CONVENTIONS.md` (keep it short) and commit it with your ticket. Examples: the renderer API, the kit API, the Look presets, the signed-URL helper.
6. Before reporting, merge the current tip of `spec/5-coded-scenes` into your branch, resolve conflicts, and re-run the checks.
7. Don't push, and don't comment on or close issues.

Report back in under 12 lines:
- the branch name and the final commit SHA;
- which acceptance criteria are met and which aren't;
- any decisions you made that the Operator should review;
- anything you couldn't verify.

Waiting: never end your turn while a background command is still running, because nothing wakes you afterwards. Wait with blocking foreground commands (timeout 600000). For example, a bash loop that sleeps 30 s while `kill -0 <pid>` succeeds and gives up after about 9 minutes, repeated until the command finishes.

Parallel runs: other agents may build at the same time.
- Keep scratch files in a subdirectory named after your ticket, e.g. `<scratchpad>/t76/`.
- **Never call the real Claude CLI or API**, or any paid provider. Use the fake `claude` with recorded results (`claude_cli.rs` pattern), wiremock and the Dry Run stand-ins. Fetching public docs pages is fine.
- Only one Chromium render runs at a time per machine. Keep renderer fixtures short (1–2 s, small viewports) so tests stay fast on the 4-core server.
- Disk is shared: keep your `target/` under the cap in your prompt, and run focused tests (`-p <crate> --test <name>`) while iterating. Never run a plain `cargo test --workspace`: each `app` test binary is about 1.3 GB and it once filled the disk. Run the tests crate by crate, with the `app` tests in batches of about 5 (`-p app --test a --test b ...`), and delete old binaries in `target/debug/deps` between batches.
- Use the `CARGO_BUILD_JOBS` value your prompt gives.
