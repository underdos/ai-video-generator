# Progress: implementing spec #75 (handoff)

## How the work is run
- **Skill:** `implement-spec`, vendored in `.claude/skills/`.
- **Closing work:** tickets are closed with `gh issue close`, so they get no PRs of their own. A draft PR (integration branch → `main`) runs CI and is opened after the first merge. Marking it ready and merging it closes #75–#87.
- **Integration branch:** `spec/5-coded-scenes`, branched from `main` @ 7803631 (0.3.0). It already carries:
  - ADR-0009 and the glossary terms (3d67028);
  - the S9 design (f4fe865, e949fc6).

  It is checked out in the primary checkout and pushed to origin.
- **Implementers:** one delegate per ticket, each in its own worktree, briefed with `docs/agents/spec-5/IMPLEMENTER.md`.
- **Merging:** if the implementer's branch already contains the integration tip and all its checks passed, fast-forward it. Otherwise use a merger briefed with `docs/agents/spec-5/MERGER.md`.
- **Run rules** (from the user, still in force):
  - At most two agents at once on the 4-core server, each with `CARGO_BUILD_JOBS=2` and a `target/` size cap.
  - Remove each worktree and branch right after its merge.
  - Chromium renders are CPU-heavy too: never run two renderer test suites at once.
- **Credentials:** Claude subscription, Telegram and Azure credentials are entered only in the app's Settings by the Operator. Agents never call the real Claude CLI or API.

## Operator decisions (2026-12-10)
- All of `/grilling` Q1–Q29 accepted as recommended. See spec #75 and ADR-0009.
- Ticket size and order left to the agent.
- A Niche is either coded or generated. Mixing them is out of scope.
- **Free path:** Azure F0 voices plus library music, so the Production costs $0.

## Design
S9 row in `design/ai-video-studio.pen`:

| Screen | Node | Content |
| --- | --- | --- |
| S9-01 | `w3nkX` | Niche editor: Sumber visual `dVV4A`, Coded Look `FU0L5`, Aset Niche `WYQWo` |
| S9-02 | `Ymg6C` | Storyboard gate with Briefs `mxUUX` |
| S9-03 | `dS7zm` | Coded Scenes gate: Preview `NttjI`, Scenes `KMjI7`, Revision `nvr1N` |
| S9-04 | `KuEzO` | Render progress |
| S9-05 | `I2vTSL` | Telegram |

S2-04 `dRqvB` gained the gate card `cmLO1`. The node IDs for each ticket are listed in that ticket.

## Blocking graph (ticket <- blockers)
- 76 Renderer: MP4 offline in headless Chromium, Docker and CI (no blockers)
- 77 Scene Kit, Coded Look, style module, public vendor routes <- 76
- 78 Coded Dry Run end to end (tracer): Briefs stand-in, Visuals, `Step::Render`, Assembly <- 77
- 79 Niche editor: Coded source and Coded Look with live sample <- 78
- 80 Scene Briefs by Claude and the Storyboard gate <- 78
- 81 Coded Scenes gate: signed URLs, CSP, live preview, approve all <- 78
- 82 Render: resolution by ratio, retry, one at a time <- 78
- 83 Niche asset library <- 79
- 84 Claude writes Coded Scenes, Quality Check, Title Card <- 80
- 85 Telegram 480p previews <- 81
- 86 Claude call limit, usage-limit pause, spending <- 84
- 87 Gate per-Scene revise, regenerate, Title Card; reopen; user manual <- 84, 86, 81
- 88 Live check (Operator, ready-for-human) <- all

**Order of work:**
- The critical path is 76 → 77 → 78 → 80 → 84 → 86 → 87.
- After #78, run a critical-path ticket alongside one of 79, 81, 82, then 83 and 85.

## Status
All implementation tickets (#76–#87) are merged into `spec/5-coded-scenes` (tip after #83: 161bb57), each fast-forwarded from its branch. Remaining:
- Open a draft PR `spec/5-coded-scenes` → `main` (not yet opened) and let CI run.
- Deploy, then the Operator does #88 (live check, `ready-for-human`).

## Decisions made by implementers, for the user to review
- **#79:** the editor's coded estimate is recomputed in the browser from the picked Narrator voice (warning badge when ElevenLabs or generated music). The sample frame has a static "Zona Captions" overlay and the caption "Contoh langsung · berulang".
- **#85:** Autopilot warning message added (migration 0051). Previews go as separate silent `sendVideo`s, not an album; limit 50,000,000 bytes. Not done: phone 2's "Final Video siap" still has two buttons instead of the design's single "Buka Publish Kit ↗".
- **#87:** one Scene change at a time (`Revising`); Line edits refused on coded Productions on reopen; `coded_scene::title_card_html` is the single Title Card builder; migration 0052.
- **#83:** migration 0053; inline description field and "Tetap hapus" warning added (not in the design); upload is a script `fetch`; asset kind derived from the file. **GLB deferred (user, 2026-12-10):** `.glb` files upload and store, but Claude is not told about them (`brief_assets` skips models), because no Scene can load one yet (no GLTFLoader in `vendor/`; preview CSP has `connect-src 'none'`). Follow-up: bundle the loader and relax the CSP for the asset route only.
- **Not verified in a browser:** the Niche editor (#79), Revision Panel (#87) and Aset Niche card (#83) were checked through SSR tests, wasm clippy and the release build only. The debug `cargo leptos build` fails on `Vec<View>.clone()` in `storyboard_gate.rs` (release passes).
