# Progress: implementing spec #41 (handoff)

## How the work is run
- **Skill:** `implement-spec`, vendored in `.claude/skills/`.
- **Closing work:** the issue tracker closes work with `gh issue close`, so tickets get no PRs of their own. A draft PR (integration branch → `main`) runs CI on every push and is opened after the first merge. When the spec is done, mark it ready; merging it closes #41–#51.
- **Integration branch:** `spec/2-operator-voice-subscription`, checked out in the primary checkout and pushed to origin.
- **Implementers:** one subagent per ticket, each in its own worktree, briefed with `docs/agents/spec-2/IMPLEMENTER.md`.
- **Merging:** if the implementer's branch already contains the integration tip and all its checks passed, fast-forward it. Otherwise use a merger briefed with `docs/agents/spec-2/MERGER.md`.
- **Run rules** (from the user, still in force):
  - At most two agents at once on the 4-core server.
  - Remove each worktree and branch right after its merge.

## Blocking graph (ticket <- blockers)
- 42 (no blockers)
- 44 (no blockers)
- 45 (no blockers)
- 46 (no blockers)
- 47 <- 44
- 48 <- 46
- 49 <- 47, 48
- 50 <- 49, 44
- 51 <- 45, 42, 46, 47, 49, 50
- 43 <- 46, 47, 50

#43 is the Operator's live check after deploy. Credentials (the Claude `setup-token` and the Azure Speech key) are entered only in the app's Settings and are never given to agents or the build server (Operator's decision, 2026-12-06). #44 and #46 work from primary docs and fakes. Never use any Claude login present on the build server.

## Status
Merged: #45 (fe532d0), #42 (8f23995), #44 (7c503af).

Next: #46 and #47 are running in parallel.

## Decisions made by implementers, for the user to review
- **#45, `change_password`:** it also takes the caller's session token and the confirmation, so it knows which session to keep and can check the confirmation the way the setup wizard does.
- **#45, check order:** the new password's length and confirmation are checked before the current password, so a form mistake doesn't use up a lockout attempt.
- **#45, Settings tabs:** the tab row is now one shared component. The Claude tab is left for #46.
- **#45, untested in a browser:** the Password page and the Keluar control were not tried in a real browser.
- **#42, environment:** `reset-password` needs only `DATABASE_URL`. It doesn't need `MASTER_KEY` and doesn't run migrations.
- **#42, wording and confirmation:** prompts and errors are in Indonesian; `--help` stays in English. Any answer other than `ya` cancels the reset and exits non-zero.
- **#42, docs:** the SQL for unlocking a locked login was replaced with "wait 15 minutes, or run `reset-password`". `Cli::role()` is now `Cli::action()`.
- **#42, untested in Docker:** the command wasn't run through `docker compose exec`, because this machine has no Docker.
- **#44, TTS route:** Azure TTS goes over the WebSocket protocol with word boundaries, because Batch Synthesis isn't on F0.
- **#44, Aligner:** the Aligner is ElevenLabs Forced Alignment (about $0.20 per audio hour), because Azure STT gives no Indonesian word timings on F0. This departs from the grilling's "Azure first"; ElevenLabs was the agreed backup.
