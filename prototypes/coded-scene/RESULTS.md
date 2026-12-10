# PROTOTYPE (throwaway) - Coded Scene feasibility, 2026-12-10

Question: can Claude (subscription, `claude -p`, no tools) write Three.js scenes that headless Chromium (SwiftShader, 4-core, no GPU)
renders to video at acceptable speed and quality? Not production code; lives only on branch `prototype/coded-scene`.

Run: `node render.mjs <scene.html> <out.mp4> [--w --h --dur]`, `node gen.mjs <outdir> <model> <effort>`.
Renderer: chrome-headless-shell 1255 + playwright-core 1.57, `--use-angle=swiftshader`, offline (routes only serve the scene folder; 0 blocked requests),
JPEG q92 screenshots piped to ffmpeg (libx264 veryfast crf20). three 0.170, gsap 3.12.5 (763 KB vendored).

## Render time (10 s, 30 fps = 300 frames)
| scene | size | total | per frame | x realtime | mp4 |
|---|---|---|---|---|---|
| hand-written (400 instances + torus knot) | 1080x1920 | 74 s | 248 ms | 7.4 | 7.2 MB |
| hand-written | 720x1280 | 43 s | 142 ms | 4.3 | 4.6 MB |
| Claude-generated (crystals, fog, particles) | 1080x1920 | 56 s | 188 ms | 5.6 | 3.7 MB |
Time is ~96% in `page.screenshot` (software GL + readback); `seek()` itself is ~1-3 ms. Launch ~0.5 s. Deterministic: no errors, same frames each run.

## Claude call (sonnet, effort medium, no tools, `--json-schema`, flags as in crates/providers/src/claude/cli.rs)
- 36 s wall, 2 turns, 1.9k input (cache-created) + 5.4k output tokens (1.4k thinking), 6.3 KB HTML.
- `total_cost_usd` = $0.061 (API-equivalent, not billed). Real subscription quota consumption NOT measured (no usage endpoint in -p output).
- First attempt worked, 0 console errors, honoured the seek(t)/offline/GSAP contract and the bottom-28% caption zone.

## Quality (see results/claude-s1-contact.png)
Good: clean motion-graphics look, readable kinetic text, palette respected, camera + glow + particles, intro/outro fades.
Defects a Quality Check should catch: final gem cropped by the frame edges at the top; keyword text overlaps the crystals;
claimed it was "Not test-rendered" (so auto-fix/QC loop is needed, as planned).

## Extrapolation for a 60 s video (6 scenes x 10 s), sequential, one Chromium at a time
- Claude, generation only: ~3.6 min, ~$0.37 API-equivalent. Worst case (QC + 2 auto-fixes per scene) up to ~3x that, 6 calls/scene.
- Render: 1080p ~6-7.5 min; 720p ~4.3 min. Both per video, background job. Frames are piped, nothing but the mp4 lands on disk (3.7-7.2 MB / 10 s).
- Docker image: chrome-headless-shell is 282 MB on disk (+ its shared libs), matching the +300 MB estimate.

## Verdict
Feasible. Render ratio 5.6-7.4x at 1080p is acceptable as a background job; threshold "above 10x -> drop to 720p" holds with headroom.
Open: real quota burn per video (measure with /usage before/after a full 6-scene run), Claude call cap of scenes x 6 looks right.
