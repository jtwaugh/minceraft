// Short-lived particles, apart from WebGL so they run in Node. The controller
// spawns a burst on each `forage_missed` event (docs/design/picking-plants.md
// note 11), snow flakes off swaying snowy foliage, and ages the list every
// frame; scene.js draws what `list` holds.
//
//   const p = createParticles();
//   p.spawnMisses(events)  burst at the position of each `forage_missed position=x,y,z` event
//   p.spawnSplash(events, bobberPos)
//                          burst at `bobberPos` ([x, y, z], or null with no bobber out) for each `fish_bite`
//                          event (fish-and-fishing.md 4.3); the event carries no position. Splash
//                          particles have sprite 'splash' and a frame 0..3 (splash_0..splash_3) running with age
//   p.spawnWake(fish, dt)  for each fish (readFish's rows) with `lured`, wake particles at its position at a
//                          steady rate, as it swims to the bobber (fish-and-fishing.md 4.3). Wake particles
//                          have sprite 'fishing_wake', a short life and no drift; unlured fish leave none
//   p.spawnSnow(cells, eye, wind, dt)
//                          flakes off the snow layers at world `cells` ([x, y, z] of each, from
//                          snowOnFoliage) near `eye`: more as `wind.strength` (0..1) rises, in bursts
//                          at the peaks of the sway wave at `wind.phase`, drifting along `wind.dir`
//   p.spawnPuff(cells, dt)
//                          a rising puff above each griddle cell ([x, y, z], the cooking ones from the
//                          station progress export) at a steady rate (cooking-stations.md 4.3). Puffs have
//                          sprite 'puff' and a frame 0..7 (puff_0..puff_7) running with age
//   p.update(dt)           age by dt seconds, drop the expired
//   p.list                 live particles: { pos: [x, y, z], vel, age, life, size, snow, sprite, frame }
//   p.count                how many are live
//
// particleTexture(p) names the art a particle is drawn with (scene.js packs
// PARTICLE_TEXTURES into the model atlas); particles without one draw as boxes.

import { B, H, swaysUnder } from '../viewer/mesh.js';
import { SWAY_WAVE } from './sway.js';

const BURST = 8;
const LIFE = 0.6; // seconds
const RISE = 0.8; // blocks per second
const SPREAD = 0.35; // blocks, around the cell's centre
const SIZE = 0.06;

const SPLASH_BURST = 6;
const SPLASH_LIFE = 0.5; // seconds
const SPLASH_FRAMES = 4;
const SPLASH_RISE = 0.6; // blocks per second
const SPLASH_SPREAD = 0.15; // blocks, around the bobber
const SPLASH_SIZE = 0.08;

const WAKE_RATE = 12; // particles per second behind one lured fish
const WAKE_LIFE = 0.4; // seconds
const WAKE_SIZE = 0.07;

const PUFF_RATE = 4; // puffs per second above one cooking cell
const PUFF_LIFE = 0.8; // seconds
const PUFF_FRAMES = 8;
const PUFF_RISE = 0.5; // blocks per second
const PUFF_SIZE = 0.25;

const SNOW_RADIUS = 24; // blocks from the eye; farther snow drops nothing
const SNOW_RATE = 0.5; // flakes per second from one cell at the peak of a full-strength gust
const SNOW_FALL = 1.1; // blocks per second
const SNOW_DRIFT = 0.25; // blocks per second, along the wind
const SNOW_LIFE = 1.6; // seconds
const SNOW_SIZE = 0.025;
const SNOW_MAX = 256; // live flakes at most

export const PARTICLE_TEXTURES = [
  ...Array.from({ length: SPLASH_FRAMES }, (_, i) => `splash_${i}`),
  'fishing_wake',
  ...Array.from({ length: PUFF_FRAMES }, (_, i) => `puff_${i}`),
];

/** The texture name particle `p` is drawn with: splash_<frame>, puff_<frame>, fishing_wake, or null (snow, misses: a box). */
export function particleTexture(p) {
  const name = p.sprite === 'splash' || p.sprite === 'puff' ? `${p.sprite}_${p.frame ?? 0}` : p.sprite;
  return PARTICLE_TEXTURES.includes(name) ? name : null;
}

/**
 * World [x, y, z] of every snow layer resting on swaying foliage (swaysUnder) in
 * the inner `size` x `size` columns of `blocks` (meshBlocks' layout and `pad`),
 * whose first inner column is world (origin[0], origin[1]).
 */
export function snowOnFoliage(blocks, size, pad, origin) {
  const w = size + 2 * pad, out = [];
  for (let z = 0; z < size; z++) for (let x = 0; x < size; x++) {
    const base = ((z + pad) * w + x + pad) * H;
    for (let y = 1; y < H; y++) {
      if (blocks[base + y] === B.snow_layer && swaysUnder(blocks[base + y - 1], false)) out.push([origin[0] + x, y, origin[1] + z]);
    }
  }
  return out;
}

export function createParticles() {
  const list = [];
  let seed = 0x9e3779b9, flakes = 0;
  const puffs = new Map(); // cell key -> puffs owed, carried between frames
  let wakes = new Map(); // lured fish id -> particles owed, carried between frames
  const rand = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 0x100000000;
  };
  return {
    list,
    get count() {
      return list.length;
    },
    spawnMisses(events) {
      for (const e of events) {
        const m = /^forage_missed position=(-?\d+),(-?\d+),(-?\d+)$/.exec(e);
        if (!m) continue;
        const [x, y, z] = m.slice(1).map(Number);
        for (let i = 0; i < BURST; i++) {
          const a = (i / BURST) * 2 * Math.PI;
          const r = SPREAD * (0.5 + 0.5 * ((i * 5) % 3) / 2);
          list.push({ pos: [x + 0.5 + r * Math.cos(a), y + 0.3, z + 0.5 + r * Math.sin(a)], vel: [0, RISE, 0], age: 0, life: LIFE, size: SIZE });
        }
      }
    },
    spawnSplash(events, bobberPos) {
      if (!bobberPos) return;
      for (const e of events) {
        if (e !== 'fish_bite' && !e.startsWith('fish_bite ')) continue;
        for (let i = 0; i < SPLASH_BURST; i++) {
          const a = (i / SPLASH_BURST) * 2 * Math.PI;
          const pos = [bobberPos[0] + SPLASH_SPREAD * Math.cos(a), bobberPos[1], bobberPos[2] + SPLASH_SPREAD * Math.sin(a)];
          list.push({ pos, vel: [0, SPLASH_RISE, 0], age: 0, life: SPLASH_LIFE, size: SPLASH_SIZE, sprite: 'splash', frame: 0 });
        }
      }
    },
    spawnWake(fish, dt) {
      const owed = new Map();
      for (const f of fish) {
        if (!f.lured) continue;
        let n = (wakes.get(f.id) ?? 0) + WAKE_RATE * dt;
        for (; n >= 1; n--) list.push({ pos: [...f.pos], vel: [0, 0, 0], age: 0, life: WAKE_LIFE, size: WAKE_SIZE, sprite: 'fishing_wake' });
        owed.set(f.id, n);
      }
      wakes = owed;
    },
    spawnPuff(cells, dt) {
      const live = new Set();
      for (const [x, y, z] of cells) {
        const key = `${x},${y},${z}`;
        live.add(key);
        let n = (puffs.get(key) ?? 0) + PUFF_RATE * dt;
        for (; n >= 1; n--) list.push({ pos: [x + 0.5, y + 1, z + 0.5], vel: [0, PUFF_RISE, 0], age: 0, life: PUFF_LIFE, size: PUFF_SIZE, sprite: 'puff', frame: 0 });
        puffs.set(key, n);
      }
      for (const key of puffs.keys()) if (!live.has(key)) puffs.delete(key);
    },
    spawnSnow(cells, eye, wind, dt) {
      const [ux, uz] = wind.dir;
      if (wind.strength <= 0 || (ux === 0 && uz === 0)) return;
      for (const [x, y, z] of cells) {
        if (flakes >= SNOW_MAX) return;
        const cx = x + 0.5, cz = z + 0.5;
        if (Math.hypot(cx - eye[0], y - eye[1], cz - eye[2]) > SNOW_RADIUS) continue;
        // the sway wave at this cell, 0..1 (squared, so flakes come at the peaks), times the wind strength
        const peak = Math.max(0, Math.sin(wind.phase + (cx * ux + cz * uz) * SWAY_WAVE));
        if (rand() >= SNOW_RATE * wind.strength * peak * peak * dt) continue;
        // off the edge the wind blows toward, anywhere along it
        const along = rand() - 0.5;
        const pos = [cx + 0.55 * ux - along * uz, y + 0.15, cz + 0.55 * uz + along * ux];
        list.push({ pos, vel: [SNOW_DRIFT * ux, -SNOW_FALL, SNOW_DRIFT * uz], age: 0, life: SNOW_LIFE * (0.7 + 0.6 * rand()), size: SNOW_SIZE, snow: true });
        flakes++;
      }
    },
    update(dt) {
      for (let i = list.length - 1; i >= 0; i--) {
        const p = list[i];
        p.age += dt;
        if (p.age >= p.life) {
          if (p.snow) flakes--;
          list.splice(i, 1);
        } else {
          for (let k = 0; k < 3; k++) p.pos[k] += p.vel[k] * dt;
          if (p.sprite === 'splash') p.frame = Math.min(SPLASH_FRAMES - 1, Math.floor((p.age / p.life) * SPLASH_FRAMES));
          else if (p.sprite === 'puff') p.frame = Math.min(PUFF_FRAMES - 1, Math.floor((p.age / p.life) * PUFF_FRAMES));
        }
      }
    },
  };
}
