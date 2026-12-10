// PROTOTYPE (throwaway): render a seek(t) HTML scene -> MP4 via headless Chromium (SwiftShader) piped to ffmpeg.
// usage: node render.mjs <scene.html> <out.mp4> [--fps 30] [--w 1080] [--h 1920] [--dur 10] [--jpeg 92]
import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import { readFile, mkdir } from 'node:fs/promises';
import path from 'node:path';

const argv = process.argv.slice(2);
const [scenePath, outPath] = argv;
const opt = (k, d) => { const i = argv.indexOf('--' + k); return i > -1 ? Number(argv[i + 1]) : d; };
const fps = opt('fps', 30), W = opt('w', 1080), H = opt('h', 1920), q = opt('jpeg', 92);
const root = path.dirname(path.resolve(scenePath));
const CHROME = '/root/.cache/ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-linux64/chrome-headless-shell';
const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.json': 'application/json' };

const t0 = Date.now();
const browser = await chromium.launch({
  executablePath: CHROME,
  args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--disable-dev-shm-usage'],
});
const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 1 });
const errors = [];
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message));
page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text()); });
// Offline sandbox: serve only files under the scene's folder; abort everything else.
let blocked = 0;
await page.route('**/*', async (route) => {
  const u = new URL(route.request().url());
  if (u.hostname !== 'scene.local') { blocked++; return route.abort(); }
  const file = path.join(root, u.pathname === '/' ? path.basename(scenePath) : u.pathname);
  if (!file.startsWith(root)) { blocked++; return route.abort(); }
  try { return route.fulfill({ body: await readFile(file), contentType: MIME[path.extname(file)] || 'application/octet-stream' }); }
  catch { return route.fulfill({ status: 404, body: 'nf' }); }
});
await page.goto('http://scene.local/', { waitUntil: 'load' });
await page.waitForFunction(() => typeof window.seek === 'function', null, { timeout: 15000 });
const dur = opt('dur', await page.evaluate(() => window.DURATION || 10));
const launchMs = Date.now() - t0;

const frames = Math.round(dur * fps);
const ff = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', String(fps), '-c:v', 'mjpeg', '-i', '-',
  '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '20', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', outPath], { stdio: ['pipe', 'inherit', 'inherit'] });
await mkdir('out', { recursive: true });
const sampleAt = new Set([0.15, 0.4, 0.65, 0.9].map((f) => Math.floor(f * frames)));
let seekMs = 0, shotMs = 0, ffMs = 0;
const r0 = Date.now();
for (let i = 0; i < frames; i++) {
  const a = Date.now();
  await page.evaluate((t) => window.seek(t), i / fps);
  const b = Date.now();
  const buf = await page.screenshot({ type: 'jpeg', quality: q });
  const c = Date.now();
  if (!ff.stdin.write(buf)) await new Promise((r) => ff.stdin.once('drain', r));
  ffMs += Date.now() - c;
  seekMs += b - a; shotMs += c - b;
  if (sampleAt.has(i)) await page.screenshot({ path: `out/${path.basename(outPath, '.mp4')}-f${i}.png` });
}
ff.stdin.end();
await new Promise((r) => ff.on('close', r));
const total = Date.now() - r0;
await browser.close();
console.log(JSON.stringify({ scene: scenePath, size: `${W}x${H}`, fps, dur, frames, launchMs, totalMs: total,
  msPerFrame: +(total / frames).toFixed(1), seekMs, shotMs, ffWriteMs: ffMs, realtimeRatio: +(total / 1000 / dur).toFixed(2), blockedRequests: blocked, errors: errors.slice(0, 5) }, null, 1));
