## Agent skills

### Issue tracker

Issues are tracked in GitHub Issues for underdos/ai-video-generator, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default vocabulary: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

## Working rules

- **Spec #75 (Coded Scenes) implementation in progress** (specs #1, #41, #54 and #64 are done and merged to main). Handoff, status and next steps: `docs/agents/spec-5/PROGRESS.md`. Environment and server setup: `docs/agents/spec-1/ENV.md`. Codebase conventions: `docs/agents/spec-1/CONVENTIONS.md`.
- **At most two agents at once** (user, 2026-12-06). Implementer and merger subagents may run two in parallel. Give each one `CARGO_BUILD_JOBS=2` and a `target/` size cap, because the disk filled up when two builds ran at once.
- **Delete worktrees right after merging.** Once a ticket branch is merged into the integration branch, run `git worktree remove --force --force` on its worktree and delete its branch. Before deleting anything, check it's merged or has no uncommitted work.
- **UI comes from pen.dev node IDs.** UI tickets reference node IDs in `design/ai-video-studio.pen` (screen codes like `S1-11` are a fallback), never images. Read nodes live through the pen.dev MCP, and edit design nodes in place so IDs stay stable.
- **Skills** used by this project are vendored in `.claude/skills/` (see its README).
