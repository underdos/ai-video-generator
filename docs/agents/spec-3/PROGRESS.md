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
- 61 User manual <- 56, 59 (unblocked from 60)
- 62 Live check (Operator, ready-for-human) <- 61

## Status
Merged: #55 (7a677fa), #57 (769e03f), #56 (26151b6), #59 (cc0f73f), #58 (31b88f7), #61 (45ce56c), #60 (6aab32f).

All tickets merged (#55–#61). Code review fixes merged (5f211aa). PR #63 is ready and targets main, and all CI checks pass. Deployed 2026-12-07 as image `0.3.0-spec54` (817bbaf), then `0.3.1-spec54` (6aa6ae3: Nano Banana 2 at 0.5K sends `image_size: "512"`, found in prod). Migrations 0037–0041 ran, existing keys became "Utama" accounts, and the Horror Niche moved to `fal:` model ids. Rollback: image `0.2.1-pre-spec54` plus `/opt/ai-video-generator/backups/pre-spec54-20261207.sql.gz`, restored together. Left: the Operator's live check #62.

## Decisions made by implementers, for the user to review
- **#55, labels:** unique ignoring case, at most 40 characters.
- **#55, migrated keys:** a SQL migration can't re-encrypt (the master key isn't in the database), so migrated rows keep their old associated data until Studio first reads them, then are re-sealed bound to their account.
- **#55, inactive rows:** show both "Aktifkan" and "Ganti key" (the design shows only "Aktifkan"); "Ganti key" also renames.
- **#55, delete:** asks for confirmation inline.
- **#55, Telegram:** a second Telegram account is refused, and Telegram stays on its own tab although S7-01 lists it.
- **#55, untested in a browser:** the server has none.
- **#57, megapixels:** a megapixel is 1024×1024 px, rounded up, as fal bills. A 1080×1920 still counts as 2 MP, so FLUX 1.1 Pro is $0.08 a still (was $0.12 in our table).
- **#57, Seedream 4.5 Edit:** needs at least 2560×1440, so Character stills are asked for at 1440×2560; only the first 10 references are sent.
- **#57, Seedance 1.0 Pro Fast:** sent as 720p 9:16 explicitly (fal defaults to 1080p); clips 2–12 s; 5 s = $0.108. Its 24 fps comes from fal's 1080p price example, not stated on the page.
- **#57, picker:** a native `<select>` with provider groups ("FLUX.2 Dev · ≈$0.29/video"), the model note under it, not the two-line custom menu of `TftIX`. The design's stale Kontext/$0.80 text was fixed in place.
- **#57, ids:** a bare fal endpoint gets `fal:` on save; an unknown prefix fails in the router and is quoted at $0. Hailuo's price was not re-checked.
- **#56, per-account limit:** the usage limit is stored on each Claude account (migration 0039). Activating an account resumes waiting Productions only if that account isn't at its own limit. Replacing the active account's token with a working one also resumes them.
- **#56, old path removed:** `save_claude_token` and `/api/claude/token` are gone; tokens use the #55 account commands.
- **#56, display:** "berlaku s.d." is the date added plus one year; Pro/Max isn't shown (unknown). The mask stays `••••••••Q8vZ` (design: `sk-ant-oat01-••••Q8vZ`). The Telegram usage-limit message doesn't name the account yet; the activity log does.
- **#56, edge case for review:** a Claude call that started before an account switch and then hits the limit records the limit on the newly active account.
- **#59, flag shape:** `out_of_credit` is `Option<Provider>`, so the pipeline knows whose account label to show. Migration 0040 adds `productions.out_of_credit_*` columns; Retry clears them.
- **#59, "Scene N dari M":** only storyboard stills and visual clips record their Scene; other steps say "lanjut dari langkah X". The adapter name prefix is dropped from the card's message; "Buka API Keys" links to `/pengaturan`.
- **#59, not done:** accounts aren't marked out of credit, and the dashboard list has no "Kredit habis" badge (not in the ticket). The fal error bodies in tests are written from documented messages, not captured.
- **#58, 429s:** any 429 coded `RESOURCE_EXHAUSTED` counts as out of credit; `rate_limit_exceeded` and `quota_exceeded` are retried. Google gives `RESOURCE_EXHAUSTED` only in prose, so a plain rate limit labelled that way would be misread.
- **#58, concurrency:** paid image/video calls take the slots of the Niche model's provider (before: always fal's). Google has its own limit `PROVIDER_CONCURRENCY_GOOGLE` (default 2).
- **#58, details:** `Api-Revision: 2026-05-20` is sent; the picker hides a provider's group when it has no models of that kind; Google stays on `gemini-3.1-flash-image` (Google now recommends Nano Banana 2.1, which has no 0.5K).
- **#58, for the live check (#62):** record a real Interactions response (tests follow the SDKs' read path); confirm the key check (`models.list` with the `x-goog-api-key` header) is free and how a restricted key answers.
- **#60, delivery:** 360p clips are asked for inline (Google's default); 720p clips ask for `delivery: "uri"` with `store: true` (docs advise `uri` above 4 MB). Either answer form is read. A `uri` file is polled every 5 s for up to 5 min, always on the configured Gemini host with the key in a header.
- **#60, limits:** each video call may take up to 10 min (no generation time documented); a model id without `@360p`/`@720p` is refused; the Indonesian picker notes for Omni were written by the implementer.
- **#60, for the live check (#62):** real `uri`/file responses, clip sizes at 360p/720p, whether `store: true` is needed, generation time, and whether Omni accepts the `Api-Revision` header.
- **Review fixes, Claude limit after a switch:** a call made with account A that hits the limit after B was activated (B not at its own limit) re-runs the step straight away with B; no pause or Telegram message then. Stand-ins report no account, so the limit or "Kredit habis" falls back to the active account.
- **Review fixes, Google 429:** out of credit only when the message says spend cap, billing, prepay or credit; any other 429 (including `RESOURCE_EXHAUSTED` rate limits) is retried. 402 stays out of credit.
- **Review fixes, regenerate at the Storyboard Gate:** out of credit shows "Kredit habis · provider, akun: pesan" at the Gate and sends one Telegram message (migration 0041); the Production stays at the Gate.
- **Disk:** a #55 build filled `target/debug/build/app` with 41 GB of test binaries (disk hit 99%). Clean stale test binaries between runs.
