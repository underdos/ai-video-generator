# Progress: implementing spec #1 (handoff)

Last updated 2026-12-04, when work moved to a new server. Work stopped at the user's request.

## How the work is run
- Skill: `implement-spec`, vendored in `.claude/skills/`. The issue tracker closes work with `gh issue close`, so there's no draft PR. At the end, comment on and close each ticket, then report the integration branch.
- Integration branch: `spec/1-ai-video-generator` (pushed to origin). Check it out in the primary checkout.
- One implementer subagent per ticket, in its own worktree (`isolation: worktree`), briefed with `docs/agents/spec-1/IMPLEMENTER.md`.
- Merging: if the implementer's branch already contains the integration tip and all its checks passed, fast-forward it directly. Otherwise use a merger subagent briefed with `docs/agents/spec-1/MERGER.md`.
- Rules (user): one agent at a time; remove each worktree and branch right after its merge. See ENV.md "Run rules".

## Status
Merged into `spec/1-ai-video-generator` (14 of 30): #2, #3, #4, #5, #6, #7, #8, #9, #10, #11, #12, #13, #14, #17.

In progress: **#15** (retries, failure state, resume after crash). Its work is on branch `ticket/15-retries-resume` (pushed), commits up to `7727011`, based on integration tip `72ea2cb`. It is not verified: fmt, clippy (server and wasm), `cargo test --workspace` and `cargo leptos build --release` haven't been run on it. Resume by starting an implementer on that branch to finish and verify, then merge.

Not started: #16, #18–#31.

## Next, in order
1. Verify and merge #15.
2. #25 (Spending page, Monthly Spending Limit).
3. Then the frontier, one at a time, preferring tickets that unblock the most: #18, #19, #20, #21 (after #17); #22 (#7, #12); #26 (#13, #12); #29 (#13); #30 (#13, #10); #16 (#14, #3, #15); #31 (#14, #15); later #23, #24, #27, #28.
4. When all are merged: run the `code-review` skill on the integration branch and fix its findings in one implementer. Then comment on and close #2–#31 and spec #1, and report the branch.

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
- #9: the "Jalankan sungguhan" banner button was left out (no command yet). "This month" is UTC. Live updates weren't tested in a browser.

## Not verifiable on the first server
No Docker (Dockerfile, compose, image scan), no GitHub Actions run, no live provider API calls.
