# Merger brief (spec #41)

Work in the primary checkout, which has `spec/2-operator-voice-subscription` checked out. Merge the branch named in your prompt into it.

- Prefer a fast-forward. Otherwise make a merge commit `Merge ticket #<n>: <title>` ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- git has no identity configured. Set `GIT_AUTHOR_NAME`/`GIT_AUTHOR_EMAIL` and `GIT_COMMITTER_NAME`/`GIT_COMMITTER_EMAIL` to `Claude` / `noreply@anthropic.com` as env vars. Don't change git config.
- Resolve conflicts so both sides' intent survives; read both tickets with `gh issue view <n>` if needed. If two migration files clash on number, renumber the incoming one so the order stays valid.
- Then run each of these in the foreground with a 600000 ms timeout, to completion:
  - `. ~/.cargo/env; cargo fmt --check`
  - `cargo clippy --all-targets -j 4 -- -D warnings`
  - `cargo clippy -p web --lib --target wasm32-unknown-unknown --no-default-features --features hydrate -j 4 -- -D warnings`
  - `cargo test --workspace -j 4`

  If any fails because of the merge, fix it in a follow-up commit.
- Don't push, and don't touch other worktrees.
- Builds and tests here are slow; a full test run can take up to an hour. Run long commands in the background and wait for them. Never report before the checks finish.

Report in under 5 lines: the tip SHA, fast-forward or merge, the conflicts you resolved, and the check results.
