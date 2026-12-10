// Scene Kit (ADR-0009, spec #75): the building blocks of a Coded Scene.
//
// Everything here is a pure function of `t` (seconds), so `seek(t)` renders the
// same frame every time: no clocks, no requestAnimationFrame, no unseeded
// randomness. A Scene stays under ~60k triangles, with no shadows and no
// post-processing. Words go in HTML above the bottom 28% of the frame, where
// Captions are burned in later.
//
// The reference for Claude is kit-api.md. A test keeps the two in sync: every
// export below and every public Stage member must appear there.
import * as THREE from 'three';

/** Text never extends below this fraction of the frame height (Captions sit below). */
export const SAFE_BOTTOM = 0.72;
/** Camera moves; how far and how fast they go depends on the Look's energy. */
export const CAMERA_MOVES = ['orbit', 'push', 'pull', 'rise', 'drift', 'still'];

const ENTRANCE = 0.7;
const EXIT = 0.5;
const MAX_TRIANGLES = 60000;
const ENERGY = { tenang: 0.5, sedang: 1, dinamis: 1.8 };

export const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));

/** Easing curves for x in 0..1. */
export const ease = {
  out: (x) => 1 - Math.pow(1 - clamp(x), 3),
  inOut: (x) => {
    x = clamp(x);
    return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
  },
  back: (x) => {
    x = clamp(x);
    const c = 1.4;
    return 1 + (c + 1) * Math.pow(x - 1, 3) + c * Math.pow(x - 1, 2);
  },
};

/** Seeded random numbers: `const r = rng(7); r()` is in [0,1), `r.range(a,b)`, `r.pick(list)`. */
export function rng(seed = 1) {
  let s = (seed >>> 0) || 1;
  const next = () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let z = s;
    z = Math.imul(z ^ (z >>> 15), z | 1);
    z ^= z + Math.imul(z ^ (z >>> 7), z | 61);
    return ((z ^ (z >>> 14)) >>> 0) / 4294967296;
  };
  next.range = (a, b) => a + (b - a) * next();
  next.pick = (list) => list[Math.floor(next() * list.length) % list.length];
  return next;
}

/** 0 to 1 over the first 0.7 s: the standard entrance. */
export const entrance = (t) => ease.out(t / ENTRANCE);
/** 1 to 0 over the last 0.5 s of a Scene `duration` long: the standard exit. */
export const exit = (t, duration) => 1 - ease.inOut((t - (duration - EXIT)) / EXIT);
/** entrance and exit together: 0 at the first and last frame, 1 in between. */
export const envelope = (t, duration) => Math.min(entrance(t), exit(t, duration));

const mix = (a, b, k) => new THREE.Color(a).lerp(new THREE.Color(b), k);

/** Material factories in the Look's colours (flat-shaded, no textures). */
export function materials(look) {
  const solid = (color) =>
    new THREE.MeshStandardMaterial({ color, roughness: 0.35, metalness: 0.25, flatShading: true });
  return {
    /** Solid in the primary colour. */
    primary: () => solid(look.palette.primary),
    /** Solid in the accent colour. */
    accent: () => solid(look.palette.accent),
    /** Solid in any colour. */
    solid,
    /** Self-lit: a colour that glows by `intensity`. */
    glow: (color = look.palette.accent, intensity = 0.7) =>
      new THREE.MeshStandardMaterial({
        color,
        emissive: color,
        emissiveIntensity: intensity,
        roughness: 0.3,
        metalness: 0.2,
        flatShading: true,
      }),
    /** See-through wireframe. */
    wire: (color = look.palette.primary, opacity = 0.5) =>
      new THREE.MeshBasicMaterial({ color, wireframe: true, transparent: true, opacity }),
  };
}

/** Ambient light plus a primary and an accent light. No shadows. */
export function lights(look) {
  const group = new THREE.Group();
  group.add(new THREE.AmbientLight(mix(look.palette.background, '#ffffff', 0.45), 1.1));
  const key = new THREE.PointLight(look.palette.primary, 45, 28);
  key.position.set(-4, 5, 4);
  const rim = new THREE.PointLight(look.palette.accent, 40, 28);
  rim.position.set(4, 3, -3);
  group.add(key, rim);
  return group;
}

function gradientTexture(look) {
  const size = 256;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const ctx = canvas.getContext('2d');
  const glow = mix(look.palette.background, look.palette.primary, 0.22).getStyle();
  const g = ctx.createRadialGradient(size / 2, size * 0.35, 8, size / 2, size * 0.45, size * 0.85);
  g.addColorStop(0, glow);
  g.addColorStop(1, look.palette.background);
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, size, size);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

function softDotTexture() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 64;
  const ctx = canvas.getContext('2d');
  const g = ctx.createRadialGradient(32, 32, 0, 32, 32, 32);
  g.addColorStop(0, 'rgba(255,255,255,1)');
  g.addColorStop(1, 'rgba(255,255,255,0)');
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, 64, 64);
  return new THREE.CanvasTexture(canvas);
}

/**
 * Floating dust. Returns `{ object, update(t) }`; positions are a function of
 * `t` and `seed`.
 * Options: count, spread, height, speed, size, color, seed.
 */
export function particles({
  count = 160,
  spread = 8,
  height = 6,
  speed = 0.25,
  size = 0.07,
  color = '#ffffff',
  seed = 1,
} = {}) {
  const r = rng(seed);
  const base = Array.from({ length: count }, () => {
    const angle = r.range(0, Math.PI * 2);
    const radius = r.range(0.8, spread);
    return [Math.cos(angle) * radius, r.range(0, height), Math.sin(angle) * radius, r.range(0, 6.28)];
  });
  const positions = new Float32Array(count * 3);
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  const material = new THREE.PointsMaterial({
    color,
    size,
    transparent: true,
    opacity: 0.75,
    depthWrite: false,
  });
  const points = new THREE.Points(geometry, material);
  points.frustumCulled = false;
  const update = (t) => {
    for (let i = 0; i < count; i++) {
      const b = base[i];
      positions[i * 3] = b[0] + Math.sin(t * 0.5 + b[3]) * 0.3;
      positions[i * 3 + 1] = (b[1] + t * speed) % height;
      positions[i * 3 + 2] = b[2] + Math.cos(t * 0.4 + b[3]) * 0.3;
    }
    geometry.attributes.position.needsUpdate = true;
  };
  update(0);
  return { object: points, update };
}

/** Applies a background style ('gradient', 'grid', 'particles', 'fog', 'solid') to `scene`. Returns `update(t)`. */
export function background(look, scene, style = look.background) {
  const bg = new THREE.Color(look.palette.background);
  scene.background = style === 'gradient' ? gradientTexture(look) : bg;
  if (style === 'grid') {
    const lines = [];
    const cell = 1;
    const extent = 24;
    for (let i = -extent; i <= extent; i += cell) {
      lines.push(i, 0, -extent, i, 0, extent, -extent, 0, i, extent, 0, i);
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(lines, 3));
    const grid = new THREE.LineSegments(
      geometry,
      new THREE.LineBasicMaterial({ color: look.palette.primary, transparent: true, opacity: 0.28 }),
    );
    grid.position.y = -1.6;
    scene.add(grid);
    scene.fog = new THREE.Fog(bg, 8, 24);
    return (t) => {
      grid.position.z = (t * 0.6) % cell;
    };
  }
  if (style === 'particles') {
    const dust = particles({ count: 260, spread: 9, height: 7, color: look.palette.primary, seed: 11 });
    dust.object.position.y = -2;
    scene.add(dust.object);
    return dust.update;
  }
  if (style === 'fog') {
    scene.fog = new THREE.Fog(bg, 7, 22);
    const r = rng(5);
    const texture = softDotTexture();
    const puffs = Array.from({ length: 7 }, (_, i) => {
      const sprite = new THREE.Sprite(
        new THREE.SpriteMaterial({
          map: texture,
          color: i % 2 ? look.palette.primary : look.palette.accent,
          transparent: true,
          opacity: 0.16,
          depthWrite: false,
        }),
      );
      const home = [r.range(-6, 6), r.range(-1, 4), r.range(-8, 2), r.range(0, 6.28)];
      sprite.scale.setScalar(r.range(7, 12));
      scene.add(sprite);
      return { sprite, home };
    });
    return (t) => {
      for (const { sprite, home } of puffs) {
        sprite.position.set(home[0] + Math.sin(t * 0.2 + home[3]) * 1.5, home[1], home[2] + Math.cos(t * 0.15 + home[3]));
      }
    };
  }
  return () => {};
}

/**
 * A camera move as a function `(t, duration, camera)`. `move` is one of
 * CAMERA_MOVES; `energy` ('tenang', 'sedang', 'dinamis') sets how far it goes.
 */
export function cameraRig(energy = 'sedang', move = 'orbit') {
  const amount = ENERGY[energy] ?? 1;
  const target = [0, 1.2, 0];
  return (t, duration, camera) => {
    const k = ease.inOut(t / duration);
    let p = [0, 2.2, 10.5];
    if (move === 'orbit') {
      const a = (-0.35 + k * 0.7) * amount;
      p = [Math.sin(a) * 10.5, 2.4 + k * 0.5 * amount, Math.cos(a) * 10.5];
    } else if (move === 'push') {
      p = [Math.sin(k * 0.3) * amount, 2.2, 11.5 - 3.5 * amount * k];
    } else if (move === 'pull') {
      p = [Math.sin(k * 0.3) * amount, 2.2, 8 + 3.5 * amount * k];
    } else if (move === 'rise') {
      p = [0, 0.3 + 3 * amount * k, 10.5];
    } else if (move === 'drift') {
      p = [Math.sin(t * 0.45) * 1.5 * amount, 2.2 + Math.sin(t * 0.3) * 0.4 * amount, 10.5];
    }
    camera.position.set(p[0], p[1], p[2]);
    camera.lookAt(target[0], target[1], target[2]);
  };
}

/**
 * A symbolic Character (no faces, no Character Reference). `kind` is
 * 'figure' (low-poly person), 'silhouette' (dark shape with an outline),
 * 'icon' (flat head-and-shoulders disc) or 'name' (an orb; the name is shown
 * by Stage.character). Returns a THREE.Group about 2.2 units tall, feet at y = 0.
 */
export function character(look, { kind = 'figure', color = look.palette.primary } = {}) {
  const group = new THREE.Group();
  const mats = materials(look);
  const flat = kind === 'silhouette' || kind === 'icon';
  const body = flat ? new THREE.MeshBasicMaterial({ color: kind === 'icon' ? color : look.palette.background }) : mats.solid(color);
  const head = flat ? body : mats.solid(mix(color, '#ffffff', 0.35));
  if (kind === 'name') {
    const orb = new THREE.Mesh(new THREE.IcosahedronGeometry(0.7, 1), mats.glow(color, 0.8));
    orb.position.y = 1.1;
    group.add(orb);
    return group;
  }
  const torso = new THREE.Mesh(new THREE.CylinderGeometry(0.42, 0.55, 1.3, 6), body);
  torso.position.y = 0.85;
  const skull = new THREE.Mesh(new THREE.IcosahedronGeometry(0.34, 0), head);
  skull.position.y = 1.85;
  group.add(torso, skull);
  if (kind === 'figure') {
    for (const side of [-1, 1]) {
      const arm = new THREE.Mesh(new THREE.CylinderGeometry(0.1, 0.12, 1.0, 5), body);
      arm.position.set(side * 0.62, 0.95, 0);
      arm.rotation.z = side * 0.18;
      group.add(arm);
    }
  }
  if (kind === 'silhouette') {
    for (const mesh of [torso, skull]) {
      group.add(outline(mesh, color));
    }
  }
  return group;
}

function outline(mesh, color) {
  const line = new THREE.LineSegments(new THREE.EdgesGeometry(mesh.geometry), new THREE.LineBasicMaterial({ color }));
  line.position.copy(mesh.position);
  return line;
}

const STYLE = `
html,body{margin:0;padding:0;overflow:hidden}
.kit-words{position:absolute;left:7%;width:86%;text-align:center;line-height:1.15;font-weight:700;opacity:0;
  text-shadow:0 4px 18px rgba(0,0,0,.55);pointer-events:none}
.kit-words span{display:inline-block;white-space:pre}
#kit-fade{position:absolute;left:0;top:0;width:100%;height:100%;pointer-events:none}
canvas{display:block}
`;

/**
 * One Scene: a WebGL canvas, a camera, lights, the Look's background, the
 * words layer and the standard entrance and exit. Build it, add parts, then
 * define `window.seek = (t) => s.seek(t)`.
 */
export class Stage {
  constructor(look, { duration, width = innerWidth, height = innerHeight } = {}) {
    if (!(duration > 0)) throw new Error('kit.stage needs a duration in seconds');
    this.look = look;
    this.duration = duration;
    this.width = width;
    this.height = height;
    this._updates = [];
    this._warned = false;
    this._tl = gsap.timeline({ paused: true });

    const style = document.createElement('style');
    style.textContent = STYLE;
    document.head.append(style);
    document.body.style.background = look.palette.background;
    document.body.style.fontFamily = `"${look.fontFamily}", sans-serif`;

    this._renderer = new THREE.WebGLRenderer({ antialias: true });
    this._renderer.setPixelRatio(1);
    this._renderer.setSize(width, height);
    document.body.prepend(this._renderer.domElement);

    this.scene = new THREE.Scene();
    this.root = new THREE.Group();
    this.scene.add(lights(look), this.root);
    this.cam = new THREE.PerspectiveCamera(50, width / height, 0.1, 80);
    this._rig = cameraRig(look.energy, 'orbit');
    this._updates.push(background(look, this.scene));

    this._fade = document.createElement('div');
    this._fade.id = 'kit-fade';
    this._fade.style.background = look.palette.background;
    document.body.append(this._fade);
    this.seek(0);
  }

  /** Chooses the camera move (one of CAMERA_MOVES); the Look's energy sets its size. */
  move(name) {
    if (!CAMERA_MOVES.includes(name)) throw new Error(`unknown camera move ${name}`);
    this._rig = cameraRig(this.look.energy, name);
    return this;
  }

  /** Adds a THREE.Object3D, or a part `{ object, update(t) }`, to the Scene. */
  add(part) {
    const object = part.object ?? part;
    this.root.add(object);
    if (part.update) this._updates.push(part.update);
    return part;
  }

  /** Dust in the Look's primary colour. Options as kit.particles. */
  particles(options = {}) {
    return this.add(particles({ color: this.look.palette.primary, ...options }));
  }

  /** Floating low-poly gems alternating primary and accent colours. Options: count, seed, radius. */
  shapes({ count = 5, seed = 3, radius = 3.2 } = {}) {
    const r = rng(seed);
    const mats = materials(this.look);
    const group = new THREE.Group();
    // Keep the gems inside a portrait frame, which is narrow.
    radius = Math.min(radius, (4.5 * this.width) / this.height * 0.7);
    const items = Array.from({ length: count }, (_, i) => {
      const gem = new THREE.Mesh(
        r.pick([new THREE.OctahedronGeometry(0.7, 0), new THREE.IcosahedronGeometry(0.6, 0), new THREE.TetrahedronGeometry(0.8, 0)]),
        i % 2 ? mats.accent() : mats.glow(this.look.palette.primary, 0.5),
      );
      const angle = (i / count) * Math.PI * 2 + r.range(-0.3, 0.3);
      const home = [Math.cos(angle) * radius, r.range(0.4, 2.8), Math.sin(angle) * radius * 0.7 - 1, r.range(0, 6.28)];
      group.add(gem);
      return { gem, home };
    });
    return this.add({
      object: group,
      update: (t) => {
        for (const { gem, home } of items) {
          gem.position.set(home[0], home[1] + Math.sin(t * 1.2 + home[3]) * 0.25, home[2]);
          gem.rotation.set(t * 0.6 + home[3], t * 0.9, 0);
        }
      },
    });
  }

  /** Rings that expand and fade on the floor, one after another. Options: count, period. */
  rings({ count = 3, period = 2.4 } = {}) {
    const group = new THREE.Group();
    const rings = Array.from({ length: count }, (_, i) => {
      const ring = new THREE.Mesh(
        new THREE.RingGeometry(0.8, 0.86, 48),
        new THREE.MeshBasicMaterial({ color: i % 2 ? this.look.palette.accent : this.look.palette.primary, transparent: true, opacity: 0, side: THREE.DoubleSide }),
      );
      ring.rotation.x = -Math.PI / 2;
      ring.position.y = -0.4;
      group.add(ring);
      return ring;
    });
    return this.add({
      object: group,
      update: (t) => {
        rings.forEach((ring, i) => {
          const k = (((t + (i * period) / count) % period) + period) % period / period;
          ring.scale.setScalar(1 + k * 4);
          ring.material.opacity = 0.6 * (1 - k);
        });
      },
    });
  }

  /**
   * A symbolic Character with its name label. Options: kind ('figure',
   * 'silhouette', 'icon', 'name'), name, color, x (world units), at (seconds).
   */
  character({ kind = 'figure', name = '', color = this.look.palette.primary, x = 0, at = 0.5 } = {}) {
    const figure = character(this.look, { kind, color });
    figure.position.set(x, -0.4, 0);
    this.add({
      object: figure,
      update: (t) => {
        const k = ease.back((t - at) / 0.7);
        figure.scale.setScalar(Math.max(0.001, k));
        figure.rotation.y = Math.sin(t * 0.8) * 0.35;
        figure.position.y = -0.4 + Math.sin(t * 1.4) * 0.05;
      },
    });
    if (name) this.text(name, { at, top: 0.6, size: 0.06, color });
    return figure;
  }

  /**
   * Words on screen, in HTML, never below SAFE_BOTTOM. Options: at, until
   * (seconds), top (fraction of the frame height where the block starts),
   * size (fraction of the frame's short side, about 0.09 is a headline),
   * reveal ('rise', 'fade', 'words', 'pop'), color. At most 6 words a block.
   */
  text(words, { at = 0.4, until = this.duration - EXIT, top = 0.3, size = 0.09, reveal = 'rise', color = this.look.palette.text } = {}) {
    const parts = String(words).trim().split(/\s+/).slice(0, 6);
    const unit = Math.min(this.width, this.height * 0.6);
    let px = size * unit;
    const usable = this.width * 0.86;
    const lines = (fontPx) => Math.max(1, Math.ceil((parts.join(' ').length * 0.62 * fontPx) / usable));
    // Shrink until the block is no taller than half the frame, then keep it above the Captions.
    while (lines(px) * px * 1.15 > this.height * 0.5 && px > 12) px *= 0.92;
    const block = lines(px) * px * 1.15;
    const topPx = Math.max(this.height * 0.04, Math.min(top * this.height, SAFE_BOTTOM * this.height - block - this.height * 0.01));

    const el = document.createElement('div');
    el.className = 'kit-words';
    el.style.top = `${topPx}px`;
    el.style.fontSize = `${px}px`;
    el.style.color = color;
    const spans = parts.map((word, i) => {
      const span = document.createElement('span');
      span.textContent = i ? ` ${word}` : word;
      el.append(span);
      return span;
    });
    document.body.append(el);

    const tl = this._tl;
    const inDur = 0.5;
    if (reveal === 'words') {
      tl.set(el, { opacity: 1 }, at);
      spans.forEach((span, i) => tl.fromTo(span, { opacity: 0, y: 30 }, { opacity: 1, y: 0, duration: 0.4, ease: 'power3.out' }, at + i * 0.18));
    } else if (reveal === 'fade') {
      tl.fromTo(el, { opacity: 0 }, { opacity: 1, duration: inDur, ease: 'power2.out' }, at);
    } else if (reveal === 'pop') {
      tl.fromTo(el, { opacity: 0, scale: 0.8 }, { opacity: 1, scale: 1, duration: 0.6, ease: 'back.out(1.7)' }, at);
    } else {
      tl.fromTo(el, { opacity: 0, y: 40 }, { opacity: 1, y: 0, duration: inDur, ease: 'power3.out' }, at);
    }
    tl.to(el, { opacity: 0, duration: 0.3, ease: 'power2.in' }, Math.max(at + inDur, until - 0.3));
    return el;
  }

  /** Positions everything for time `t` (seconds) and renders. A pure function of `t`. */
  seek(t) {
    t = clamp(t, 0, this.duration);
    this._tl.time(t);
    for (const update of this._updates) update(t);
    this._rig(t, this.duration, this.cam);
    const grow = 0.94 + 0.06 * entrance(t);
    this.root.scale.setScalar(grow * (0.97 + 0.03 * exit(t, this.duration)));
    this._fade.style.opacity = String(1 - envelope(t, this.duration));
    this._renderer.render(this.scene, this.cam);
    const triangles = this._renderer.info.render.triangles;
    if (triangles > MAX_TRIANGLES && !this._warned) {
      this._warned = true;
      console.error(`Scene has ${triangles} triangles; keep it under ${MAX_TRIANGLES}`);
    }
  }
}

/** A Stage for `look` lasting `duration` seconds: `kit.stage(look, { duration: 6 })`. */
export function stage(look, options) {
  return new Stage(look, options);
}

/**
 * The Title Card: the Scene's key words on a moving background, no Claude.
 * Options: duration, words (list of phrases, shown one after another),
 * camera (a CAMERA_MOVES name). Returns the Stage.
 */
export function titleCard(look, { duration, words = [], camera = 'drift' } = {}) {
  const s = new Stage(look, { duration });
  s.move(camera);
  const gem = new THREE.Group();
  const mats = materials(look);
  const core = new THREE.Mesh(new THREE.IcosahedronGeometry(1, 0), mats.glow(look.palette.accent, 0.5));
  gem.add(core, new THREE.Mesh(new THREE.IcosahedronGeometry(1.45, 0), mats.wire(look.palette.primary, 0.45)));
  gem.position.set(0, 1.2, 0);
  s.add({
    object: gem,
    update: (t) => {
      gem.rotation.set(t * 0.4, t * 0.7, 0);
    },
  });
  const phrases = words.length ? words : [''];
  const slot = (duration - 0.9) / phrases.length;
  phrases.forEach((phrase, i) => {
    if (!phrase) return;
    const at = 0.5 + i * slot;
    s.text(phrase, { at, until: i === phrases.length - 1 ? duration - 0.5 : at + slot, top: 0.28, reveal: 'rise' });
  });
  return s;
}
