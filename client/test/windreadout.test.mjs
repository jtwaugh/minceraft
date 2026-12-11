// Run: node --test client/test/windreadout.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, Wind } from '../pkg/game_web.js';
import { formatWind } from '../windreadout.js';

initSync({ module: readFileSync(new URL('../pkg/game_web_bg.wasm', import.meta.url)) });

test('zero wind is calm, with no NaN', () => {
  assert.equal(formatWind(0, 0, 0), 'wind calm 0.0 b/s (gust 0.00)');
  assert.ok(!formatWind(0, 0, NaN).includes('NaN'));
});

test('compass points toward where the wind blows', () => {
  assert.match(formatWind(0, -2, 0.2), /^wind N 2\.0 b\/s/);
  assert.match(formatWind(2, 0, 0.2), /^wind E /);
  assert.match(formatWind(0, 2, 0.2), /^wind S /);
  assert.match(formatWind(-2, 0, 0.2), /^wind W /);
  assert.match(formatWind(1, -1, 0.2), /^wind NE /);
  assert.match(formatWind(-1, -1, 0.2), /^wind NW /);
});

test('a strong wind prints speed and gust', () => {
  assert.equal(formatWind(6, 8, 1), 'wind SE 10.0 b/s (gust 1.00)');
});

test('roughness and multiplier print with 2 decimals', () => {
  assert.equal(formatWind(6, 8, 0.45, 0.62, 0.713), 'wind SE 10.0 b/s (gust 0.45) R 0.62 x0.71');
});

test('calm wind still shows roughness', () => {
  assert.equal(formatWind(0, 0, 0, 0.5, 1), 'wind calm 0.0 b/s (gust 0.00) R 0.50 x1.00');
});

test('non-finite or missing inputs print as 0, never NaN', () => {
  assert.equal(formatWind(1, 0, 0.1, NaN, Infinity), 'wind E 1.0 b/s (gust 0.10) R 0.00 x0.00');
  assert.equal(formatWind(1, 0, 0.1, undefined, 0.5), 'wind E 1.0 b/s (gust 0.10) R 0.00 x0.50');
  assert.ok(!formatWind(NaN, NaN, undefined, NaN, NaN).includes('NaN'));
});

test('exposure, shelter and a signed turn append after roughness', () => {
  assert.equal(formatWind(6, 8, 0.45, 0.62, 0.713, 1.049, 0.9, 0.123), 'wind SE 10.0 b/s (gust 0.45) R 0.62 x0.71 E 1.05 S 0.90 T +0.12');
  assert.equal(formatWind(6, 8, 0.45, 0.62, 0.713, 1, 1, -0.5), 'wind SE 10.0 b/s (gust 0.45) R 0.62 x0.71 E 1.00 S 1.00 T -0.50');
  assert.equal(formatWind(6, 8, 0.45, 0.62, 0.713, 1, 1, 0), 'wind SE 10.0 b/s (gust 0.45) R 0.62 x0.71 E 1.00 S 1.00 T +0.00');
});

test('calm wind still shows the terrain factors', () => {
  assert.equal(formatWind(0, 0, 0, 0.5, 1, 0.8, 0.7, 0), 'wind calm 0.0 b/s (gust 0.00) R 0.50 x1.00 E 0.80 S 0.70 T +0.00');
});

test('omitting the terrain factors leaves the line as before', () => {
  assert.equal(formatWind(6, 8, 0.45, 0.62, 0.713), 'wind SE 10.0 b/s (gust 0.45) R 0.62 x0.71');
  assert.equal(formatWind(6, 8, 1), 'wind SE 10.0 b/s (gust 1.00)');
  assert.ok(!formatWind(6, 8, 1, 0.5, 1, undefined, undefined, undefined).includes(' E '));
});

test('non-finite terrain factors print as 0, never NaN', () => {
  assert.equal(formatWind(1, 0, 0.1, 0.5, 1, NaN, Infinity, NaN), 'wind E 1.0 b/s (gust 0.10) R 0.50 x1.00 E 0.00 S 0.00 T +0.00');
  assert.equal(formatWind(1, 0, 0.1, 0.5, 1, undefined, 0.9, undefined), 'wind E 1.0 b/s (gust 0.10) R 0.50 x1.00 E 0.00 S 0.90 T +0.00');
});

test('real wasm Wind: terrain factors print in range', () => {
  const w = new Wind(12345n);
  for (const [x, z] of [[0, 0], [12.5, -4.2], [-800, 300], [5000, -7000]]) {
    const y = w.surface_height(x, z) + 1.6;
    const [e, s, t] = w.terrain_factors(x, y, z, 100.25);
    assert.ok(e > 0 && Number.isFinite(e), `E ${e}`);
    assert.ok(s > 0 && s <= 1, `S ${s}`);
    assert.ok(t >= -1 && t <= 1, `T ${t}`);
    assert.match(formatWind(1, 0, 0.5, 0.5, 1, e, s, t), / E \d\.\d\d S \d\.\d\d T [+-]\d\.\d\d$/);
  }
});

test('real wasm Wind: R in [0, 1], multiplier in (0, 1]', () => {
  const w = new Wind(12345n);
  for (const [x, z] of [[0, 0], [12.5, -4.2], [-800, 300], [5000, -7000]]) {
    const r = w.roughness(x, z);
    const m = w.ground_multiplier(x, z);
    assert.ok(r >= 0 && r <= 1, `R ${r}`);
    assert.ok(m > 0 && m <= 1, `multiplier ${m}`);
    assert.match(formatWind(1, 0, 0.5, r, m), / R \d\.\d\d x\d\.\d\d$/);
  }
});
