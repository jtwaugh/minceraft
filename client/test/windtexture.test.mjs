// The terrain wind grid on the real wasm Wind. Needs ./build.sh first.
// Run: node --test client/test/windtexture.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, Wind } from '../pkg/game_web.js';
import { createWindTexture, FLOATS_PER_CELL } from '../windtexture.js';

initSync({ module: readFileSync(new URL('../pkg/game_web_bg.wasm', import.meta.url)) });

const cellAt = (g, wx, wz) => {
  const i = Math.floor((wx - g.origin[0]) / g.cellSize);
  const k = Math.floor((wz - g.origin[1]) / g.cellSize);
  assert.ok(i >= 0 && i < g.width && k >= 0 && k < g.width, 'cell outside the grid');
  const at = FLOATS_PER_CELL * (k * g.width + i);
  return [...g.data.slice(at, at + FLOATS_PER_CELL)];
};

test('the origin moves only in whole cells and the grid holds the player', () => {
  const tex = createWindTexture(new Wind(12345n));
  let prev = null;
  for (let s = 0; s < 80; s++) {
    const x = 3.7 + s * 1.3;
    const z = -20.2 + s * 0.9;
    const g = tex.update(x, 70, z, 500, false);
    assert.equal(g.data.length, g.width * g.width * FLOATS_PER_CELL);
    assert.ok(g.origin[0] % g.cellSize === 0);
    assert.ok(g.origin[1] % g.cellSize === 0);
    assert.ok(x >= g.origin[0] && x < g.origin[0] + g.width * g.cellSize);
    assert.ok(z >= g.origin[1] && z < g.origin[1] + g.width * g.cellSize);
    if (prev) {
      assert.ok(Math.abs(g.origin[0] - prev[0]) <= g.cellSize && Math.abs(g.origin[1] - prev[1]) <= g.cellSize);
    }
    prev = [...g.origin];
  }
});

test('a world cell keeps its value as the player crosses cell boundaries', () => {
  const tex = createWindTexture(new Wind(12345n));
  const probes = [[40, 40], [48.5, 33], [30.2, 55.9]];
  const base = tex.update(36, 70, 36, 800.5, false);
  const want = probes.map(([x, z]) => cellAt(base, x, z));
  const origins = new Set();
  for (const [px, pz] of [[36, 36], [44.5, 36], [52, 41], [31.9, 47.3], [60, 28], [20, 60]]) {
    const g = tex.update(px, 70, pz, 800.5, false);
    origins.add(g.origin.join());
    probes.forEach(([x, z], j) => assert.deepEqual(cellAt(g, x, z), want[j], `probe ${j} at player ${px},${pz}`));
  }
  assert.ok(origins.size > 1, 'the player crossed no cell boundary');
});

test('the grid is not all neutral on a real seed', () => {
  const g = createWindTexture(new Wind(12345n)).update(0, 70, 0, 100, false);
  assert.ok([...g.data].some((v, i) => i % FLOATS_PER_CELL === 2 && v !== 1));
});

test('reduced motion fills a neutral grid with the same shape', () => {
  const tex = createWindTexture(new Wind(12345n));
  const g = tex.update(10, 70, 10, 100, true);
  assert.equal(g.data.length, g.width * g.width * FLOATS_PER_CELL);
  for (let i = 0; i < g.data.length; i += FLOATS_PER_CELL) {
    assert.deepEqual([g.data[i], g.data[i + 1], g.data[i + 2]], [0, 0, 1]);
  }
  const live = tex.update(10, 70, 10, 100, false);
  assert.ok([...live.data].some(v => v !== 0 && v !== 1));
});
