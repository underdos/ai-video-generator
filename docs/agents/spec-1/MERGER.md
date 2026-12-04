# Merger brief (spec #1)
Work in the primary checkout, which has `spec/1-ai-video-generator` checked out. Merge the branch named in your prompt into it.
- Prefer fast-forward; otherwise a merge commit `Merge ticket #<n>: <title>` ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- git has no identity: set GIT_AUTHOR_NAME/EMAIL and GIT_COMMITTER_NAME/EMAIL to `Claude` / `noreply@anthropic.com` as env vars. Don't change git config.
- Resolve conflicts preserving both sides' intent (read both tickets with `gh issue view <n>` if needed). Migration files with clashing numbers/timestamps: renumber the incoming one so ordering stays valid.
- Then run, each in the foreground with a 600000 ms timeout, to completion: `. ~/.cargo/env; cargo fmt --check`, `cargo clippy --all-targets -j 4 -- -D warnings`, `cargo clippy -p web --lib --target wasm32-unknown-unknown --no-default-features --features hydrate -j 4 -- -D warnings`, `cargo test --workspace -j 4`. If they fail because of the merge, fix it in a follow-up commit.
- Do not push. Do not touch other worktrees.
Report in under 5 lines: tip SHA, ff or merge, conflicts resolved, check results.
- Builds and tests here are slow (disk-bound); a full test run can take an hour. Run long commands in the background and wait for them; never report before checks finish.
