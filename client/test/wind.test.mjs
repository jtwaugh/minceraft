// The wasm Wind export matches the native game::wind_field::Wind (1e-9).
// Needs ./build.sh first. Run: node --test client/test/wind.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, Wind } from '../pkg/game_web.js';

initSync({ module: readFileSync(new URL('../pkg/game_web_bg.wasm', import.meta.url)) });

// [seed, x, z, ticks, dx, dz, strength], computed natively at the surface
// height (terrain, roughness drag and gusts).
const NATIVE = [
  [12345, 0.3, 0.7, 0.0, 11.999726934556724, -0.08095366621627846, 0.9999999999999999],
  [12345, 12.5, -4.2, 100.25, 11.754682965734947, -2.414006705678487, 1.0],
  [12345, -80.1, 33.3, 5000.75, 2.5006031350731206, 4.818752043437653, 0.4524116495644334],
  [12345, 1000.9, 250.4, 123456.5, -2.8562833307236066, 8.016007611491695, 0.7091403857883066],
  [7, 0.3, 0.7, 0.0, 0.09031252571453631, -11.999660147174964, 1.0],
  [7, 12.5, -4.2, 100.25, 0.052816681325500166, -11.999883766027644, 1.0],
  [7, -80.1, 33.3, 5000.75, -11.046730011151517, -4.687190636268638, 1.0],
  [7, 1000.9, 250.4, 123456.5, -10.436690582286229, -5.922456389845172, 0.9999999999999999],
  [987654321, 0.3, 0.7, 0.0, -0.09655660990789046, -11.999611527923857, 1.0],
  [987654321, 12.5, -4.2, 100.25, 0.2728251476801571, -11.996898200734774, 0.9999999999999999],
  [987654321, -80.1, 33.3, 5000.75, -2.0290363677699426, -5.093778867499964, 0.45691881521716754],
  [987654321, 1000.9, 250.4, 123456.5, -2.5509504215595715, 7.776416487837966, 0.682010922879972],
];

const near = (a, b, what) => assert.ok(Math.abs(a - b) <= 1e-9, `${what}: ${a} vs ${b}`);

test('wasm wind matches native values', () => {
  for (const [seed, x, z, t, dx, dz, s] of NATIVE) {
    const w = new Wind(BigInt(seed));
    const [gx, gz] = w.at(x, w.surface_height(x, z), z, t);
    near(gx, dx, `dx seed ${seed} at ${x},${z},${t}`);
    near(gz, dz, `dz seed ${seed} at ${x},${z},${t}`);
    near(w.strength(gx, gz), s, `strength seed ${seed}`);
  }
});

test('direction is a unit vector, zero for zero wind', () => {
  const [x, z] = Wind.direction(3, 4);
  near(x, 0.6, 'x');
  near(z, 0.8, 'z');
  assert.deepEqual([...Wind.direction(0, 0)], [0, 0]);
});
