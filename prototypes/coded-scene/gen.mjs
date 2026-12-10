// PROTOTYPE (throwaway): ask `claude -p` (subscription login, no tools) for one Coded Scene; print usage.
// usage: node gen.mjs <outdir> <model> <effort>
import { spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync, symlinkSync, existsSync } from 'node:fs';
import path from 'node:path';
const [outdir = 'gen/s1', model = 'sonnet', effort = 'medium'] = process.argv.slice(2);

const SYSTEM = `You write ONE self-contained HTML file that renders a 10-second animated vertical video scene (1080x1920) with Three.js and GSAP.
HARD CONTRACT (the file is rendered frame by frame by a headless browser with no network):
- Include exactly: <script type="importmap">{"imports":{"three":"./vendor/three.module.min.js"}}</script> and <script src="./vendor/gsap.min.js"></script>. No other external URLs, fonts or images. Use font-family 'DejaVu Sans' only.
- Page is exactly innerWidth x innerHeight (1080x1920); body margin 0, overflow hidden. WebGLRenderer with setPixelRatio(1).
- Define window.DURATION = 10 and window.seek = (t) => { ... } where t is seconds from 0 to DURATION. seek MUST be a pure function of t: it sets every object, camera and GSAP timeline position (use a paused gsap timeline and tl.time(t)) and then calls renderer.render. NEVER use requestAnimationFrame, Date.now, performance.now or Math.random (use a seeded PRNG). Call seek(0) once at the end.
- On-screen text goes in HTML elements animated by the GSAP timeline, never in canvas. Keep all text above the bottom 28% of the screen (captions are burned in there later). Max 6 words per text block, text at least 90px.
- The scene animates itself in during the first 0.7s and out during the last 0.5s (hard cut after).
- Keep geometry modest (software rendering): at most ~60k triangles, no post-processing, no shadows.
Return only the JSON requested.`;
const SCHEMA = { type: 'object', properties: { html: { type: 'string' }, notes: { type: 'string' } }, required: ['html'] };
const BRIEF = `Scene brief:
- Concept: "3 kebiasaan kecil, hasil besar" (3 small habits, big results). Three glowing low-poly crystals rise one after another from a dark floor and merge into one big rotating gem.
- On-screen text: title "3 KEBIASAAN KECIL" in the first 3s, then keywords "BANGUN PAGI", "JALAN 10 MENIT", "CATAT" as each crystal appears, finally "HASIL BESAR".
- Look: dark navy background, teal (#2dd4bf) and warm orange (#fb923c) accents, soft fog. Camera: slow dolly in and a gentle orbit, calm energy.
- Narration (for timing, not shown): 10 seconds, three beats at ~2.5s, ~5s, ~7.5s.`;

const args = ['-p', '--output-format', 'json', '--no-session-persistence', '--model', model, '--effort', effort,
  '--setting-sources', '', '--strict-mcp-config', '--disable-slash-commands', '--permission-mode', 'dontAsk',
  '--system-prompt', SYSTEM, '--json-schema', JSON.stringify(SCHEMA), '--tools', ''];
const t0 = Date.now();
const r = spawnSync('claude', args, { input: BRIEF, cwd: '/tmp/claude-0/-root-work-ai-video-generator/a79b4adc-9fc7-4cab-8209-74646189f0f5/scratchpad', encoding: 'utf8', maxBuffer: 64e6, timeout: 600000,
  env: { ...process.env, DISABLE_AUTOUPDATER: '1', CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: '1' } });
const wall = Date.now() - t0;
if (r.status !== 0) { console.error('exit', r.status, r.stderr.slice(0, 800), r.stdout.slice(0, 800)); process.exit(1); }
const j = JSON.parse(r.stdout);
const so = j.structured_output;
mkdirSync(outdir, { recursive: true });
writeFileSync(path.join(outdir, 'raw.json'), JSON.stringify({ ...j, structured_output: undefined }, null, 1));
if (so?.html) {
  writeFileSync(path.join(outdir, 'scene.html'), so.html);
  if (!existsSync(path.join(outdir, 'vendor'))) symlinkSync(path.resolve('vendor'), path.join(outdir, 'vendor'));
}
console.log(JSON.stringify({ model, effort, wallMs: wall, apiMs: j.duration_api_ms, turns: j.num_turns, costUsdEquivalent: j.total_cost_usd, usage: j.usage, htmlChars: so?.html?.length, notes: so?.notes?.slice(0, 300), is_error: j.is_error, subtype: j.subtype }, null, 1));
