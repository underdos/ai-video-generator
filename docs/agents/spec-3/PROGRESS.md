# Progress: implementing spec #54 (handoff)

## How the work is run
- **Skill:** `implement-spec`, vendored in `.claude/skills/`.
- **Closing work:** tickets are closed with `gh issue close`, so they get no PRs of their own. A draft PR (integration branch → `spec/2-operator-voice-subscription` while PR #53 is open, then → `main`) runs CI and is opened after the first merge. Marking it ready and merging it closes #54–#61.
- **Integration branch:** `spec/3-google-media-accounts`, branched from `spec/2-operator-voice-subscription` (PR #53 not merged yet). It is checked out in the primary checkout and pushed to origin.
- **Implementers:** one subagent per ticket, each in its own worktree, briefed with `docs/agents/spec-3/IMPLEMENTER.md`.
- **Merging:** if the implementer's branch already contains the integration tip and all its checks passed, fast-forward it. Otherwise use a merger briefed with `docs/agents/spec-3/MERGER.md`.
- **Run rules** (from the user, still in force):
  - At most two agents at once on the 4-core server, each with `CARGO_BUILD_JOBS=2` and a `target/` size cap.
  - Remove each worktree and branch right after its merge.
- **Credentials** (Google, fal, Claude) are entered only in the app's Settings by the Operator. Agents work from docs (`docs/research/gemini-media.md`, `docs/research/image-video-providers.md`) and fakes, and never call paid APIs.

## Design
S7 row in `design/ai-video-studio.pen`: S7-01 `cYlQv`, S7-02 `pa3h5`, S7-03 `GY1Bp`, S7-04 `MANmR`. Node IDs per ticket are in each ticket.

## Blocking graph (ticket <- blockers)
- 55 Provider Accounts (no blockers)
- 56 Claude tokens as accounts <- 55
- 57 model ids, cheaper fal models, grouped picker (unblocked from 55 on 2026-12-06; account label in the picker waits for 55)
- 58 Google provider + Nano Banana 2 <- 55, 57
- 59 Out of credit <- 55
- 60 Google Omni Flash <- 58
- 61 User manual <- 56, 59, 60
- 62 Live check (Operator, ready-for-human) <- 61

## Status
Merged: #55 (7a677fa).

In progress: #57 and #56 (implementers in their own worktrees).

## Decisions made by implementers, for the user to review
- **#55, labels:** unique ignoring case, at most 40 characters.
- **#55, migrated keys:** a SQL migration can't re-encrypt (the master key isn't in the database), so migrated rows keep their old associated data until Studio first reads them, then are re-sealed bound to their account.
- **#55, inactive rows:** show both "Aktifkan" and "Ganti key" (the design shows only "Aktifkan"); "Ganti key" also renames.
- **#55, delete:** asks for confirmation inline.
- **#55, Telegram:** a second Telegram account is refused, and Telegram stays on its own tab although S7-01 lists it.
- **#55, untested in a browser:** the server has none.
- **Disk:** a #55 build filled `target/debug/build/app` with 41 GB of test binaries (disk hit 99%). Clean stale test binaries between runs.
