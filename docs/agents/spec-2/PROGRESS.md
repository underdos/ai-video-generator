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
Merged: #45 (fe532d0), #42 (8f23995), #44 (7c503af), #46 (eb62aed), #48 (c8235fd), #47 (05acf94), #51 part 1 (d76e42f), #49 (b6a69d1), #50 (ee65711), #51 part 2 (d85ca00).

Done. All tickets and the code-review fixes (8d780a3) are merged. PR #53 is ready for review. Left for the Operator: #43 (enter the Claude token and the Azure key in Settings after deploy, then run the live check) and the decisions below.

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
- **#46, default backend:** installs that already have an Anthropic key migrate to the API-key backend; new installs default to the subscription. The Anthropic key is no longer required in the setup wizard.
- **#46, usage-limit pause:**
  - Times are in WIB.
  - A paused Production stays "running" and keeps its place in line.
  - It resumes 1 minute after the reset, or after 1 hour if the reset time can't be parsed.
- **#46, Settings badges:** the Valid badge says "dites <date>". "Ditolak" shows only on a failed save; it isn't stored.
- **#46, ADR-0007:** it notes that Anthropic's policy says developers "may not collect, store, or intermediate" Claude.ai tokens, and the app stores the token, encrypted. This is part of the risk the Operator accepted.
- **#46, unverified until #43:** web search and images under subscription auth, `structured_output` with no tools, the `Read(./**)` scoping, the exact usage-limit result, and `--setting-sources ""`.
- **#46, Docker image:** the CLI 2.1.336 adds about 425 MB. Neither the Docker build nor the Trivy scan of the binary has been run.
- **#48, note length:** notes over 120 characters are cut at a word with "…", the Operator's edits too. An empty note is stored as none.
- **#48, content check:** editing only a note still marks the content check "sebelum diedit".
- **#48, test helpers:** Studio test helpers now give tests direct database access for setup.
- **#48, flaky test:** `the_publish_kit_is_written_by_sonnet` (CLI adapter) failed once with "file not found" and passed on rerun.
- **#47, Azure errors and limits:**
  - HTTP 429 is retried; 403 fails at once.
  - Azure concurrency defaults to 1 (`PROVIDER_CONCURRENCY_AZURE`), plus a limit of 20 requests per 60 s.
  - The region is stored in plain text next to the encrypted key.
- **#47, voice ids:** an id with no provider is read as ElevenLabs. Voicing an `operator` voice fails as fatal until #49.
- **#47, previews:** Azure voice previews are generated on demand and cached under `<data>/voice-previews/`.
- **#47, deferred:** the REST + Aligner fallback route is not built; it's only needed if #43 shows the WebSocket route failing.
- **Disk:** during #46/#47 the disk filled to 0 bytes and the test Postgres went into recovery. Production in Docker stayed healthy. Keep `target/` small.
- **#51 part 1, Video Budget:** a low Video Budget alone doesn't make every Scene an Animated Still; below what's already spent plus the music, it pauses for a budget decision. The manual recommends the "Tanpa Motion Clip" video model instead.
- **#51 part 1, stills with Characters:** these always use FLUX Kontext (about $0.08), whatever the Niche model.
- **#51 part 1, Azure voices:** Azure has only two Indonesian voices, Gadis and Ardi.
- **#51 part 1, Content ID:** the Pixabay Content ID steps come from a secondary source (HeyGen help).
- **#49, pipeline strip:** the "Rekaman" step shows in every Production's pipeline strip.
- **#49, spending limit:** reaching the monthly spending limit now pauses at Recording instead of Voices.
- **#49, takes:** they upload raw to `/media/rekaman/{production}/{line}` when recording stops; the newest take wins.
- **#49, Recurring Characters:** two of them can't both use "Suara saya", because the distinct-voice rule applies.
- **#49, teleprompter navigation:** it moves only between Recorded Lines.
- **#49, total length:** the total counts a 150 ms gap between Lines.
- **#49, untested in a browser:** microphone recording, the microphone-refused message and playback were not tried in a real browser.
- **#50, cleanup:** takes are converted to mono, trimmed, normalised to −16 LUFS and saved as MP3 (browser takes get encoded twice). Trimming goes through a temp WAV first, because ffmpeg 6.1 hangs when trim and loudnorm share one pass.
- **#50, confidence:** an alignment is "not confident" when the loss is above 1.0 or the word counts don't match; tune this at #43. Captions use the script's words with ElevenLabs timings.
- **#50, ledger:** alignment is charged under a new Alignment category at $0.20 per audio hour, even if the Production leaves the gate before the take is saved.
- **#50, design:** the "Timing perkiraan" badge reuses the warning Badge and has no design node.
- **Review fixes, spending limit:** with the subscription backend, the Idea, Story and Publish Kit steps aren't held by the spending limit, and neither are YouTube calls (always $0). A step on that unheld list must never gain a paid call (see CONVENTIONS.md).
- **Review fixes, VoiceProvider matches:** these were left as they are, because each one maps something different.
