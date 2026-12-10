# Scene Kit

A Coded Scene is one HTML file. Compose it from the kit; add your own Three.js only for what the kit lacks. Everything is a pure function of `t` (seconds), so a Scene can be rendered frame by frame.

## Skeleton

```html
<!doctype html>
<html><head><meta charset="utf-8">
<link rel="stylesheet" href="./vendor/fonts.css">
<script type="importmap">{"imports": {"three": "./vendor/three.module.min.js", "kit": "./kit/kit.js", "style": "./style.js"}}</script>
<script src="./vendor/gsap.min.js"></script>
</head><body>
<script type="module">
import * as THREE from 'three';
import * as kit from 'kit';
import { look } from 'style';
window.DURATION = 6;                       // the Scene's length in seconds, exactly as given
const s = kit.stage(look, { duration: window.DURATION });
s.move('push');
s.shapes();
s.text('Tiga kebiasaan kecil', { at: 0.4, top: 0.15, reveal: 'words' });
window.seek = (t) => s.seek(t);            // renders frame t; nothing else may animate
</script></body></html>
```

Rules: the Scene sets `window.DURATION` and defines `window.seek`. No `requestAnimationFrame`, `Date.now`, `new Date`, `performance.now`, `Math.random` (use `kit.rng`), no network, no fonts but the Look's. Keep under 60k triangles; no shadows, no post-processing. `look` (from `style`) has `palette.{background,primary,accent,text}` (hex), `font`, `fontFamily`, `background`, `energy`: use it, do not hard-code colours or fonts. Joins are hard cuts; the kit fades each Scene in over 0.7 s and out over 0.5 s by itself.

## Stage

`s = kit.stage(look, { duration })` makes the canvas, camera, lights, the Look's background and the entrance/exit. Members:

- `s.scene`, `s.root`, `s.cam`, `s.look`, `s.duration`, `s.width`, `s.height`: the THREE scene, the group that scales in and out (add your meshes to `s.root`), the perspective camera and the Look.
- `s.move(name)`: camera move, one of `kit.CAMERA_MOVES` (`orbit`, `push`, `pull`, `rise`, `drift`, `still`). The Look's energy (tenang, sedang, dinamis) sets how far and fast it goes.
- `s.add(part)`: adds a `THREE.Object3D`, or a part `{ object, update(t) }`; returns it. `update(t)` must position things from `t` alone.
- `s.text(words, { at, until, top, size, reveal, color })`: on-screen words in HTML. At most 6 words a block. `at`/`until` in seconds; `top` is where the block starts as a fraction of the frame height (0 top); `size` about 0.09 for a headline, 0.06 for a line; `reveal` is `rise`, `fade`, `words` or `pop`. The kit keeps the text above `kit.SAFE_BOTTOM` (72% of the height): Captions are burned in below. Never place words yourself.
- `s.particles({ count, spread, height, speed, size, color, seed })`: drifting dust.
- `s.shapes({ count, seed, radius })`: floating low-poly gems in the primary and accent colours.
- `s.rings({ count, period })`: rings that expand and fade on the floor.
- `s.character({ kind, name, color, x, at })`: a symbolic Character, `kind` is `figure`, `silhouette`, `icon` or `name`; the name is shown as text. Never draw faces or realistic people.
- `s.seek(t)`: positions everything for `t` and renders.

## Helpers

- `kit.titleCard(look, { duration, words, camera })`: a finished Stage showing each phrase of `words` in turn on a moving background.
- `kit.rng(seed)`: seeded random; `r()` is in [0,1), `r.range(a, b)`, `r.pick(list)`.
- `kit.materials(look)`: material factories `primary()`, `accent()`, `solid(color)`, `glow(color, intensity)`, `wire(color, opacity)`.
- `kit.lights(look)`: the default lights (already in every Stage).
- `kit.particles(options)`: the part behind `s.particles`.
- `kit.background(look, scene, style)`: applies `gradient`, `grid`, `particles`, `fog` or `solid`; returns `update(t)`. A Stage already does this for `look.background`.
- `kit.cameraRig(energy, move)`: returns `(t, duration, camera)` that places the camera.
- `kit.character(look, { kind, color })`: the 3D group behind `s.character`.
- `kit.ease.out(x)`, `kit.ease.inOut(x)`, `kit.ease.back(x)`, `kit.clamp(x, a, b)`: x in 0..1.
- `kit.entrance(t)`, `kit.exit(t, duration)`, `kit.envelope(t, duration)`: 0..1 factors for the first 0.7 s, the last 0.5 s and both. Use them to scale or fade your own objects.
- `kit.Stage`: the class behind `kit.stage`.

## Own animation

Use a paused GSAP timeline for your own HTML (`gsap.timeline({ paused: true })`, then `tl.time(t)` inside `seek`) or plain math on `t`. Extra per-frame work goes in a part's `update(t)`.
