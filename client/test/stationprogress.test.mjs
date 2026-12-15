import test from 'node:test';
import assert from 'node:assert/strict';
import { stationBars, fillFraction, BAR_WIDTH, BAR_LIFT } from '../stationprogress.js';
import { raftMatrix } from '../raftmodel.js';

const IDENTITY = raftMatrix([0, 0, 0], 0, [0, 0], 0);
const centre = (m) => [m[12], m[13], m[14]];
const near = (a, b) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < 1e-4, `${a} vs ${b}`));
const at = (progress, total, done = false, cell = [3, 5, 2]) => ({ cell, station: 'butcher_block', progress, total, done });

test('no stations, no bars', () => {
  assert.deepEqual(stationBars([], IDENTITY), []);
});

test('in progress: a track and a fill of progress / total from the left end', () => {
  const [track, fill] = stationBars([at(2, 8)], IDENTITY);
  assert.deepEqual([track.part, fill.part], ['track', 'fill']);
  assert.equal(fillFraction(at(2, 8)), 0.25);
  assert.ok(Math.abs(fill.model[0] - BAR_WIDTH * 0.25) < 1e-6);
  near(centre(track.model), [3.5, 5 + 1 + BAR_LIFT, 2.5]);
  // The fill's left end is the track's left end.
  assert.ok(Math.abs(fill.model[12] - fill.model[0] / 2 - (track.model[12] - BAR_WIDTH / 2)) < 1e-6);
});

test('no fill at zero progress, a full fill at the total', () => {
  assert.deepEqual(stationBars([at(0, 8)], IDENTITY).map((b) => b.part), ['track']);
  const [, fill] = stationBars([at(8, 8)], IDENTITY);
  assert.ok(Math.abs(fill.model[0] - BAR_WIDTH) < 1e-6);
});

test('finished: a done tick only', () => {
  assert.deepEqual(stationBars([at(6, 6, true)], IDENTITY).map((b) => b.part), ['tick']);
});

test('no work and not done: nothing', () => {
  assert.deepEqual(stationBars([at(0, 0)], IDENTITY), []);
});

test('bar poses are the station-top position under the raft transform', () => {
  const raft = raftMatrix([10, 1, -4], Math.PI / 2, [8, 8], 0);
  const [track] = stationBars([at(1, 2, false, [0, 4, 7])], raft);
  const p = [0.5, 4 + 1 + BAR_LIFT, 7.5];
  const want = [0, 1, 2].map((r) => raft[r] * p[0] + raft[4 + r] * p[1] + raft[8 + r] * p[2] + raft[12 + r]);
  near(centre(track.model), want);
});

test('world cells are made region-local', () => {
  const raft = raftMatrix([0, 0, 0], 0, [0, 0], -32);
  const [t] = stationBars([at(0, 0, true, [0, 64, 0])], raft, -32);
  near(centre(t.model), [0.5, 65 + BAR_LIFT, 0.5]);
});
