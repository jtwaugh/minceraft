import test from 'node:test';
import assert from 'node:assert/strict';
import { chestModel } from '../chest.js';
import { chestRows, chestPanelSize, chestSlotAt } from '../chestui.js';

const set = { batches: { b: { textures: { fish: ['.'] } } } };
const labelOf = (name) => name.toUpperCase();

test('chestModel yields one entry per slot, icons for items, null for empty', () => {
  const m = chestModel(set, ['fish', null, 'mystery'], labelOf);
  assert.equal(m.length, 3);
  assert.deepEqual(m[0], { name: 'fish', label: 'FISH', frame: 'slot', icon: 'fish' });
  assert.deepEqual(m[1], { name: null, label: null, frame: 'slot', icon: null });
  assert.deepEqual([m[2].label, m[2].icon], ['MYSTERY', null]);
});

test('rows are ceil(slots / columns)', () => {
  assert.equal(chestRows(10, 5), 2);
  assert.equal(chestRows(11, 5), 3);
  assert.equal(chestRows(0, 5), 0);
});

test('chestPanelSize pads around and between slots', () => {
  assert.deepEqual(chestPanelSize(10, 5, 10, 10, 3), { w: 68, h: 29 });
  assert.deepEqual(chestPanelSize(3, 5, 10, 10, 3), { w: 42, h: 16 });
});

test('chestSlotAt hits slots and misses padding, gaps and the empty tail', () => {
  const at = (x, y) => chestSlotAt(x, y, 7, 5, 10, 10, 3);
  assert.equal(at(3, 3), 0);
  assert.equal(at(12, 12), 0);
  assert.equal(at(13, 3), -1);
  assert.equal(at(16, 3), 1);
  assert.equal(at(3, 16), 5);
  assert.equal(at(16, 16), 6);
  assert.equal(at(29, 16), -1);
  assert.equal(at(1, 1), -1);
  assert.equal(at(-1, 5), -1);
  assert.equal(at(200, 5), -1);
});
