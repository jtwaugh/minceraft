import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { FIXED_WIND, SWAY_FLOOR, gridCell, swayOffset, swayPhase, trunkLean, SWAY_AMPLITUDE, SWAY_WAVE, TRUNK_SWAY_AMPLITUDE } from '../sway.js';

test('sway: zero at weight 0, bounded by the amplitude', () => {
  for (const [x, z, p] of [[0, 0, 0], [13.5, -7, 2], [-100, 55, 5]]) {
    assert.ok(swayOffset(0, x, z, p, FIXED_WIND).every((d) => d === 0));
    const [dx, dz] = swayOffset(1, x, z, p, FIXED_WIND);
    assert.ok(Math.abs(dx) <= SWAY_AMPLITUDE && Math.abs(dz) <= SWAY_AMPLITUDE);
  }
});

test('sway: varies with time and world position, scales with weight', () => {
  assert.notDeepEqual(swayOffset(1, 3, 4, 0, FIXED_WIND), swayOffset(1, 3, 4, 1, FIXED_WIND));
  assert.notDeepEqual(swayOffset(1, 3, 4, 0, FIXED_WIND), swayOffset(1, 9, 4, 0, FIXED_WIND));
  const [fx] = swayOffset(1, 3, 4, 0.5, FIXED_WIND), [hx] = swayOffset(0.5, 3, 4, 0.5, FIXED_WIND);
  assert.ok(Math.abs(hx - fx / 2) < 1e-12);
});

test('sway phase: wraps, and is still when motion is reduced', () => {
  assert.equal(swayPhase(123456, true), 0);
  const p = swayPhase(1e9, false);
  assert.ok(p >= 0 && p < 2 * Math.PI);
});

test('trunk lean: zero at weight 0, grows with weight, same wave as plants', () => {
  assert.ok(TRUNK_SWAY_AMPLITUDE > 0 && TRUNK_SWAY_AMPLITUDE < SWAY_AMPLITUDE);
  const still = swayPhase(123456, true);
  for (const [x, z, p] of [[1, 1, still + 1], [13.5, -7, 2], [-100, 55, 5]]) {
    assert.ok(trunkLean(0, x, z, p, FIXED_WIND).every((d) => d === 0));
    const mag = (w) => Math.hypot(...trunkLean(w, x, z, p, FIXED_WIND));
    assert.ok(mag(0.25) < mag(0.5) && mag(0.5) < mag(1));
    const k = TRUNK_SWAY_AMPLITUDE / SWAY_AMPLITUDE;
    const [lx, lz] = trunkLean(1, x, z, p, FIXED_WIND), [px, pz] = swayOffset(1, x, z, p, FIXED_WIND);
    assert.ok(Math.abs(lx - px * k) < 1e-12 && Math.abs(lz - pz * k) < 1e-12);
  }
});

test('trunk lean: at weight 1 never exceeds half a texel (0.03 blocks)', () => {
  let max = 0;
  for (let x = -40; x <= 40; x += 0.5) {
    for (let z = -40; z <= 40; z += 0.5) {
      for (let p = 0; p < 2 * Math.PI; p += 0.25) max = Math.max(max, Math.hypot(...trunkLean(1, x, z, p, FIXED_WIND)));
    }
  }
  assert.ok(max <= 0.03, `max lean ${max}`);
  assert.ok(Math.SQRT2 * TRUNK_SWAY_AMPLITUDE <= 0.03); // bound on any (x, z, phase)
});

// The vertex shader in scene.js, read as text (it needs WebGL to run).
const scene = readFileSync(new URL('../scene.js', import.meta.url), 'utf8');
const swayGlsl = new Function('SWAY_WAVE', 'SWAY_FLOOR', `return ${scene.match(/const swayGlsl = (\(amplitude\) => `[^`]*`);/)[1]};`)(SWAY_WAVE, SWAY_FLOOR);

/** Runs the GLSL of `swayGlsl(amplitude)` as JS for a vertex at world (x, z) with weight `top` over `grid`: its [dx, dz]. */
function runGlsl(amplitude, top, x, z, swayPhase, windStrength, grid) {
  const lines = swayGlsl(amplitude).split('\n').map((l) => l.trim());
  assert.equal(lines.length, 5);
  assert.match(lines[0], /^float k = [\d.]+;$/);
  assert.equal(lines[1], 'ivec2 wc = clamp(ivec2(floor((w.xz - windGrid.xy) / windGrid.z)), ivec2(0), ivec2(windGridWidth - 1));');
  assert.equal(lines[2], 'vec3 wcell = texelFetch(windTex, wc, 0).xyz;');
  assert.equal(lines[3], 'vec2 wd = wcell.xy;');
  const js = [
    lines[0].replace('float k', 'const k'),
    'const wc = [0, 1].map((i) => Math.min(Math.max(Math.floor((w[i ? "z" : "x"] - windGrid[i]) / windGrid[2]), 0), windGridWidth - 1));',
    'const wcell = [...windTex.slice(3 * (wc[1] * windGridWidth + wc[0]), 3 * (wc[1] * windGridWidth + wc[0]) + 3)];',
    'const wd = wcell;',
    lines[4].replace(/clamp\(windStrength \* wcell\.z, 0\.0, 1\.0\)/, 'Math.min(Math.max(windStrength * wcell[2], 0), 1)')
      .replace(/w\.xz \+= (.*) \* top \* sin\(swayPhase \+ dot\(w\.xz, wd\) \* k\) \* wd;$/,
        'const a = $1 * top * Math.sin(swayPhase + (w.x * wd[0] + w.z * wd[1]) * k); return [a * wd[0], a * wd[1]];'),
  ].join('\n');
  return new Function('w', 'top', 'swayPhase', 'windStrength', 'windTex', 'windGrid', 'windGridWidth', js)(
    { x, z }, top, swayPhase, windStrength, grid.data, [...grid.origin, grid.cellSize], grid.width);
}

// A 3x3 grid of 4-block cells with its corner at (-4, -4): the centre cell is exposed, the one east of it sheltered.
const cells = Array.from({ length: 9 }, () => [1, 0, 1]);
cells[4] = [0.6, 0.8, 1.5]; cells[5] = [-0.6, 0.8, 0.2]; cells[0] = [0, 0, 1];
const GRID = { data: Float32Array.from(cells.flat()), origin: [-4, -4], cellSize: 4, width: 3 };
const SPOTS = [[1, 0, 0], [0.5, 1.5, 2.5], [0.25, 5, 1], [1, -100, 55], [1, -3, -3], [0, 3, 4]];

test('sway shader: cutout and opaque programs share one wave built from the sway.js constants', () => {
  assert.match(swayGlsl(SWAY_AMPLITUDE), new RegExp(`float k = ${SWAY_WAVE.toFixed(3)};`));
  assert.match(swayGlsl(SWAY_AMPLITUDE), new RegExp(`${SWAY_FLOOR.toFixed(3)} \\+ ${(1 - SWAY_FLOOR).toFixed(3)} \\* clamp\\(windStrength \\* wcell\\.z`));
  assert.equal(scene.match(/sin\(swayPhase/g).length, 1); // one wave, no second one
  assert.match(scene, /\$\{cut \? `[^`]*mirrors swayOffset in sway\.js[^`]*\$\{swayGlsl\(SWAY_AMPLITUDE\)\}` : `[^`]*mirrors trunkLean in sway\.js[^`]*\$\{swayGlsl\(TRUNK_SWAY_AMPLITUDE\)\}`\}/);
});

test('sway shader: emitted wave matches swayOffset (cutout) and trunkLean (opaque) for texture direction and factor', () => {
  for (const strength of [0, 0.4, 1]) {
    for (const [w, x, z] of SPOTS) {
      const wind = { dir: [1, 0], strength }, cell = gridCell(GRID, x, z), p = 2;
      const cut = runGlsl(SWAY_AMPLITUDE, w, x, z, p, strength, GRID), plant = swayOffset(w, x, z, p, wind, SWAY_AMPLITUDE, cell);
      const solid = runGlsl(TRUNK_SWAY_AMPLITUDE, w, x, z, p, strength, GRID), lean = trunkLean(w, x, z, p, wind, cell);
      for (let i = 0; i < 2; i++) {
        assert.ok(Math.abs(cut[i] - plant[i]) < 1e-4, `cutout ${cut} vs ${plant}`);
        assert.ok(Math.abs(solid[i] - lean[i]) < 1e-4, `opaque ${solid} vs ${lean}`);
      }
    }
  }
  assert.deepEqual(gridCell(GRID, 1, 1).map((v) => Math.round(v * 10) / 10), [0.6, 0.8, 1.5]); // the non-trivial cell
});

test('sway: a sheltered cell sways less than an exposed one at equal front wind', () => {
  const wind = { dir: [1, 0], strength: 0.5 }, peak = (cell) => Math.hypot(...swayOffset(1, 0, 0, Math.PI / 2, wind, SWAY_AMPLITUDE, cell));
  assert.ok(peak([1, 0, 0.2]) < peak([1, 0, 1]) && peak([1, 0, 1]) < peak([1, 0, 1.5]));
  assert.ok(peak([1, 0, 100]) <= SWAY_AMPLITUDE + 1e-12); // capped at full strength
});

test('sway: reduced motion gives no sway from the neutral grid, and a calm cell is still', () => {
  const neutral = { data: new Float32Array([0, 0, 1]), origin: [0, 0], cellSize: 4, width: 1 };
  const still = swayPhase(5000, true);
  assert.equal(still, 0);
  assert.ok(swayOffset(1, 3, 4, still, FIXED_WIND, SWAY_AMPLITUDE, gridCell(neutral, 3, 4)).every((d) => d === 0));
  assert.ok(runGlsl(SWAY_AMPLITUDE, 1, 3, 4, still, 1, neutral).every((d) => d === 0));
});

test('sway shader: every program gets the wind uniforms each frame; reduced motion zeroes dir and phase', () => {
  const bind = scene.match(/const bind = \(prog, a\) => \{[\s\S]*?\n {2}\};/)[0];
  assert.match(bind, /uniform1f\(prog\.u\('swayPhase'\), wind\.phase\)/);
  assert.match(bind, /uniform3f\(prog\.u\('windGrid'\), windGrid\.origin\[0\], windGrid\.origin\[1\], windGrid\.cellSize\)/);
  assert.match(bind, /uniform1f\(prog\.u\('windStrength'\), wind\.strength\)/);
  assert.match(scene, /const wind = windState\.frame\(eye\[0\], eye\[1\], eye\[2\]/); // one query per frame, at the eye
  assert.match(scene, /if \(reducedMotion\.matches\) wind\.dir = \[0, 0\];/);
  assert.match(scene, /bind\(solidProg, 1\); drawParts\(solidProg, meshes\.opaque\);/);
  // zero phase: no motion at any weight
  assert.equal(swayPhase(5000, true), 0);
});

const wind = (dir, strength) => ({ dir, strength });
const EAST = wind([1, 0], 1), WEST = wind([-1, 0], 1);

test('sway: leans along dir, and reversing dir reverses the lean', () => {
  for (const [x, z, p] of [[0, 0, 1], [13.5, -7, 2], [-100, 55, 5]]) {
    const [ex, ez] = swayOffset(1, x, z, p, EAST), [wx, wz] = swayOffset(1, x, z, p, WEST);
    assert.equal(Math.abs(ez), 0);
    const [nx, nz] = swayOffset(1, x, z, p, wind([0, 1], 1));
    assert.equal(Math.abs(nx), 0);
    assert.ok(Math.abs(nz) <= SWAY_AMPLITUDE);
  }
  // at the origin the wave is sin(phase) either way, so the lean is exactly opposite
  const [ex] = swayOffset(1, 0, 0, 1, EAST), [wx] = swayOffset(1, 0, 0, 1, WEST);
  assert.ok(ex > 0 && Math.abs(ex + wx) < 1e-12);
});

test('sway: the wave travels along dir (coordinate is position dotted with dir)', () => {
  const d = [0.6, 0.8], w = wind(d, 1);
  const base = swayOffset(1, 0, 0, 0.3, w);
  // moving perpendicular to dir keeps the wave coordinate
  const side = swayOffset(1, 0.8 * 5, -0.6 * 5, 0.3, w);
  assert.ok(Math.abs(base[0] - side[0]) < 1e-12 && Math.abs(base[1] - side[1]) < 1e-12);
  // moving one wavelength along dir does too
  const L = 2 * Math.PI / SWAY_WAVE, far = swayOffset(1, d[0] * L, d[1] * L, 0.3, w);
  assert.ok(Math.abs(base[0] - far[0]) < 1e-9 && Math.abs(base[1] - far[1]) < 1e-9);
});

test('sway: strength scales the amplitude from the floor; zero dir is still', () => {
  const peak = (s) => Math.hypot(...swayOffset(1, 0, 0, Math.PI / 2, wind([1, 0], s)));
  assert.ok(Math.abs(peak(1) - SWAY_AMPLITUDE) < 1e-12);
  assert.ok(Math.abs(peak(0) - SWAY_AMPLITUDE * SWAY_FLOOR) < 1e-12);
  assert.ok(peak(0.25) < peak(0.5) && peak(0.5) < peak(1));
  assert.ok(swayOffset(1, 3, 4, 1, wind([0, 0], 1)).every((d) => d === 0));
});

test('sway: weight 0 stays planted and offsets stay bounded for any wind', () => {
  for (const d of [[1, 0], [0, -1], [0.6, 0.8], [0, 0]]) {
    for (const s of [0, 0.5, 1]) {
      for (let p = 0; p < 7; p += 0.5) {
        assert.ok(swayOffset(0, 5, 9, p, wind(d, s)).every((v) => v === 0));
        assert.ok(Math.hypot(...swayOffset(1, 5, 9, p, wind(d, s))) <= SWAY_AMPLITUDE + 1e-12);
        assert.ok(Math.hypot(...trunkLean(1, 5, 9, p, wind(d, s))) <= TRUNK_SWAY_AMPLITUDE + 1e-12);
      }
    }
  }
});
