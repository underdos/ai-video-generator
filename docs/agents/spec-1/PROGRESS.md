# Progress: implementing spec #1 (handoff)

Last updated 2026-12-04, on the second server (see ENV.md).

## How the work is run
- Skill: `implement-spec`, vendored in `.claude/skills/`. The issue tracker closes work with `gh issue close`, so tickets get no PRs. Draft PR #32 (integration branch → `main`) exists only so CI and Security run on every push; don't merge it until the spec is done. At the end, comment on and close each ticket, then report the integration branch.
- Integration branch: `spec/1-ai-video-generator` (pushed to origin). Check it out in the primary checkout.
- One implementer subagent per ticket, in its own worktree (`isolation: worktree`), briefed with `docs/agents/spec-1/IMPLEMENTER.md`.
- Merging: if the implementer's branch already contains the integration tip and all its checks passed, fast-forward it directly. Otherwise use a merger subagent briefed with `docs/agents/spec-1/MERGER.md`.
- Rules (user): at most two agents at once on the second server (was one); remove each worktree and branch right after its merge. See ENV.md "Run rules".

## Status
Merged into `spec/1-ai-video-generator` (30 of 30): #2–#31.

Done. Final code review findings fixed (34290bb); all 8 CI/Security checks passed on 5b3ba99. PR #32 is ready for review and closes #1–#31 on merge. Left for the user: review the decisions below, the review items left open (Kontext for reference stills, global login lockout, ElevenLabs speech-only keys, design scope creep), and the manual deploy setup in `docs/deploy.md`.

Not started: none.

## Next, in order
1. Frontier, at most two agents at once (user allowed parallel on the second server), preferring tickets that unblock the most: #27 (#26, #19); #28 (#26); #29 (#13); #30 (#13, #10); #16 (#14, #3, #15); #31 (#14, #15).
2. When all are merged: run the `code-review` skill on the integration branch and fix its findings in one implementer. Then comment on and close #2–#31 and spec #1, and report the branch.

## Blocking graph (ticket <- blockers)
3<-2 4<-2 5<-4 6<-4 7<-6,5 8<-6 9<-8 10<-5,8 11<-8,5 12<-5,8 13<-8,11 14<-13,10 15<-8 16<-14,3,15 17<-10,8 18<-17 19<-12,10,17 20<-17 21<-5,17,10 22<-7,12 23<-10,22,11 24<-12,23 25<-8 26<-13,12 27<-26,19 28<-26 29<-13 30<-13,10 31<-14,15

Next free migration number: 0015 (#15's branch may already use it; check `crates/db/migrations/`).

## Decisions made by implementers, for the user to review
- #3: the image scan uses `--ignore-unfixed`, because the Debian base image has 51 HIGH findings with no fix.
- #4: login lockout is global (anyone can lock the Operator out for 15 min). The design has no logout button. The Secure cookie flag is set only behind an HTTPS proxy and is unverified. `chrono` was swapped for `time` (cargo-deny advisory).
- #5: `MASTER_KEY` (64 hex chars) is required at startup. A key that can't be decrypted shows as empty. If the provider is unreachable, the key isn't saved. The wizard has no "Kembali" button. ElevenLabs speech-only keys are rejected by the check.
- #6: English word rate is 2.6 words/s. An unknown Niche returns 200, not 404.
- #11: the ElevenLabs cost header and the $0.30/1k-char default come from docs and weren't checked live. Duration fit is its own writer step (at most 2 passes).
- #12: fal.ai per-model prices are list prices set by the implementer. The storyboard estimate is $0 until Slice 4.
- #13: a real Production needs a Niche music library until #29. The DejaVu caption font was added to the Dockerfile and CI (unverified).
- #14: retention is a fixed 14-day default (setting in #31). "Captions terbakar" follows the current Niche setting. Clipboard needs HTTPS.
- #17: "Tolak semua" ends the Production. Ideas are scored by a second Opus call after unstructured web search. A missing YouTube key skips that source. The web_search tool version is unverified live.
- #16: release-please uses the `simple` type with toml updaters; release, image and deploy are one chained workflow; signed attestations only run when the repo is public or `SIGNED_ATTESTATIONS=true`; Operator setup in `docs/deploy.md`; nothing run on GitHub/VPS.
- #31: reopened Productions auto-pass gates, never re-fit the Story, keep existing Motion Clips (unless a redone Scene is re-checked by Quality Check); retention `WORKING_FILES_RETENTION_DAYS` (default 14); reopen cost estimates use list prices.
- #28: an Animated Still is never remade automatically (fails → pause); a Scene is Downgraded early if the budget can't pay another clip attempt; pause buttons and the Niche toggle card have no pen.dev node; real Claude quality adapter (Sonnet 5.5) unverified live.
- #30: refused Sound Effects are logged and skipped; SFX never duck the music; price $0.30 per 1k credits (40 credits/s fallback), unverified live.
- #27: "Back to Story Gate" just returns there (no auto-shorten, no shorter-story estimate; the estimate can't drop once paused); Raise suggests the estimate rounded up to $0.50; new status `cancelled`; dashboard waiting tile still counts a paused row under Storyboard.
- #29: "AI only" music failure fails the Music step (retry button) instead of the design's pause; ElevenLabs Music $0.15/min from the pricing page; ducking −6..−30 dB (default −18); Musik & SFX tab not compared in a browser.
- #24: new Characters' reference prompt is built from their Scenes (writer gives no look); stills with references always use fal.ai `flux-pro/kontext/max/multi` ($0.08 and fields assumed); a Recurring Character without a reference is logged and drawn without one.
- #21: first private chat to send /start is linked (extra "Putuskan" unlink button); message links use the web address last seen on the Telegram tab (none = no link buttons); Autopilot summary daily after 20:00 WIB; real Telegram API unverified.
- #23: new Characters' fallback voices (no key / Dry Run) are ElevenLabs default voice ids written from memory, unverified live; Lines still name Characters by text.
- #20: schedule times are WIB (UTC+7); saving never starts a past run; after downtime only the latest missed run starts; a run is skipped (not made up) while the spending limit is reached; "(notifikasi Telegram)" dropped from the gate reminder until #21.
- #22: Character usage count matches Lines by Character name (switch to ids if #23 links them); real fal.ai/ElevenLabs calls unverified.
- #18: expired Backlog entries stay listed 7 days; "N kedaluwarsa minggu ini" = expired in the past week (could mean expiring this week).
- #26: fal.ai video prices/clip lengths/field names are unverified live; the still goes as a base64 data URI (size limit untested); music isn't in the estimate; Storyboard Gate Autopilot holds when any Scene was downgraded.
- #25: Dry Runs keep running at the limit; a running step finishes and can overshoot it. Default limit $150.
- #19: Story Gate Autopilot passes only with no Content Rule violation and all claims evidenced; Backlog expiry range 1–30 days (default 7). Budget pause under Autopilot is for #26.
- #15: `Queue::retry` now runs in the caller's transaction (fenced like complete/fail). The failed screen hides the live Now card, although the design still shows it.
- #9: the "Jalankan sungguhan" banner button was left out (no command yet). "This month" is UTC. Live updates weren't tested in a browser.

## Not verifiable on the first server
No Docker (Dockerfile, compose, image scan), no GitHub Actions run, no live provider API calls.
