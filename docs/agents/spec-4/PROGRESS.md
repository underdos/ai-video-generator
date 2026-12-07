# Progress: implementing spec #64 (handoff)

## How the work is run
- **Skill:** `implement-spec`, vendored in `.claude/skills/`.
- **Closing work:** tickets are closed with `gh issue close`, so they get no PRs of their own. A draft PR (integration branch → `spec/3-google-media-accounts` while PR #63 is open, then → `main`) runs CI and is opened after the first merge. Marking it ready and merging it closes #64–#71.
- **Integration branch:** `spec/4-runware-custom-llm`, branched from `spec/3-google-media-accounts` @ d2f66af (PR #63 not merged yet). It is checked out in the primary checkout and pushed to origin.
- **Implementers:** one delegate per ticket, each in its own worktree, briefed with `docs/agents/spec-4/IMPLEMENTER.md`.
- **Merging:** if the implementer's branch already contains the integration tip and all its checks passed, fast-forward it. Otherwise use a merger briefed with `docs/agents/spec-4/MERGER.md`.
- **Run rules** (from the user, still in force):
  - At most two agents at once on the 4-core server, each with `CARGO_BUILD_JOBS=2` and a `target/` size cap.
  - Remove each worktree and branch right after its merge.
- **Credentials** (Runware, LLM servers, Google, fal, Claude) are entered only in the app's Settings by the Operator. Agents work from docs and mock servers and never call paid APIs.

## Operator decisions (2026-12-07)
- Custom provider endpoint is for language models only: an OpenAI-compatible endpoint. Self-hosted image and video models are out of scope.
- Claude or LLM Custom is chosen per task: Penulisan and Quality Check. Riset stays on Claude.
- New Niches default to Runware: Seedream 5.5 and Seedance 1.0 Pro Fast.
- The Google Free Tier 429 fix ships in this spec (#67).

## Design
S8 row in `design/ai-video-studio.pen`: S8-01 `taBso`, S8-02 `BtCy5`, S8-03 `u1dxVa`. Out of credit reuses S7-04 `MANmR`. Node IDs per ticket are in each ticket.

## Blocking graph (ticket <- blockers)
- 65 Runware provider (no blockers)
- 66 LLM Custom accounts (no blockers)
- 67 Google Free Tier 429 (no blockers)
- 68 Runware stills <- 65
- 69 Runware Motion Clips + manual <- 65
- 70 Penulisan on LLM Custom + settings + ADR-0008 <- 66
- 71 Quality Check on LLM Custom <- 70
- 72 Live check (Operator, ready-for-human) <- 68, 69, 71, 67

## Status
Merged: #65 (75da420), #68 (33fabae), #66 (3ce3098), #69 (3306726), #70 (e617310), #67 (03d13f8), #71 (455b95a).

All code tickets merged. Code review fixes merged (e65d97f; list in `docs/agents/spec-4/REVIEW.md`). Deployed 2026-12-07 as image `0.4.0-spec64` (653c144, which includes serde_json 1.0.157 for RUSTSEC-2026-0649/0650, found by cargo-deny in CI). Migrations 0042–0045 ran, and the server compose file got `extra_hosts`. Rollback: image `0.3.1-pre-spec64` plus `/opt/ai-video-generator/backups/pre-spec64-20261207.sql.gz` and `backups/docker-compose.pre-spec64.yml`, restored together. Left: the Operator's live check #72.

Deploy note: #70 added `extra_hosts: host.docker.internal:host-gateway` to the compose files. The server's `/opt/ai-video-generator/docker-compose.yml` is a separate copy and needs the same line.

## Decisions made by implementers, for the user to review
- #65:
  - **Key check:** `accountManagement`/`getDetails`.
  - **402:** any 402 is out of credit (the raw code isn't documented).
  - **Retry wait:** `ProviderError::retry_after`; Studio waits the longer of Runware's wait and its backoff.
  - **UI:** the Runware group always shows, and the wizard lists Runware as optional.
- #68:
  - **AIRs:** `bytedance:seedream@5.5` and `@5.0-flash`; references go in `inputs.referenceImages`.
  - **Estimate:** 2 references per Character still.
  - **Delivery:** base64.
  - **No resend:** a still past the 120 s sync wait is polled by `taskUUID`.
  - **Price:** 5.0 Flash at $0.01926.
  - **Picker:** the video picker stays fal-first until #69.
- #66:
  - **Wizard:** LLM Custom is out of `Provider::ALL`, so it has no wizard row and no concurrency limit.
  - **Keyless accounts:** an empty encrypted key means no `Authorization` header.
  - **Editing:** an empty key field keeps the saved key.
  - **Key check:** the test chat allows 256 tokens, and a 404 on `/models` means unreachable.
  - **Migration:** 0043.
- #69:
  - **AIRs:** Kling 2.5 Turbo Std `klingai:6@0`, Seedance `bytedance:2@2`.
  - **Seedance request:** sent at 704×1248, with whole seconds.
  - **Price:** $0.02059/s.
  - **Resend:** after `taskNotFound`, sent once more under the same `taskUUID` (`conflictTaskUUID` guards against double billing).
  - **Restarts:** the task memory is in-process.
  - **Migration:** 0044.
  - **Manual:** §15.
- #70:
  - **Migration 0045:** `writer_model`, `quality_model` and token columns on `spending`.
  - **Prompts:** shared in `providers::writer::prompts`.
  - **Spending Limit:** LLM Custom calls are never held by the Monthly Spending Limit.
  - **Compose:** `extra_hosts` added.
  - **Manual:** ch. 16.
- #67: the Free Tier hint repeats Google's URL; tidy it in review.
- #71:
  - **Failure message:** every failed image test gives one alert plus " Pesan server: …".
  - **Timeout:** 60 s for the image test.
  - **Account switch:** no re-test (manual §16.5).
  - **Shared prompts:** Quality Check prompts live in `providers::quality::prompts`.
- Review fixes:
  - **429 on submit:** every 4xx on a Runware submit, 429 included, forgets the task; only 5xx or no answer keeps it.
  - **Slow stills:** a still not ready after 5 min is retryable and polled again.
  - **One adapter:** `OpenAiCompatModel` serves writing and Quality Check, with a 10-min timeout.
  - **Design nodes:** `ImageModel::design_node` puts pen.dev IDs in studio.
- **Disk:** a full `cargo test --workspace` in a worktree filled the disk once, because each `app` test binary is about 1.3 GB. Run the `app` tests in batches and prune `target/`.
