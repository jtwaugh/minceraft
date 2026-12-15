import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ALPHA, SCENES, sceneById, menuEntries, playEnabled } from '../scenes.js';

const testPlay = (entries) => entries.find((e) => e.key === 'testplay');

test('scene list is the open world (no id) and raft', () => {
  assert.equal(SCENES[0].id, null);
  assert.deepEqual(SCENES.map((s) => s.name), ['Open world', 'Raft']);
  assert.ok(SCENES.some((s) => s.id === 'raft'));
  assert.equal(typeof ALPHA, 'boolean');
});

test('alpha on: Test play is listed with an alpha label', () => {
  const tp = testPlay(menuEntries(true, false));
  assert.ok(tp);
  assert.match(tp.name, /alpha/);
  assert.deepEqual(tp.scenes.map((s) => s.href), ['client/', 'client/?scene=raft']);
});

test('alpha off, no debug: Test play is absent, World gen stays', () => {
  const entries = menuEntries(false, false);
  assert.equal(testPlay(entries), undefined);
  assert.ok(entries.some((e) => e.key === 'worldgen'));
});

test('alpha off, debug on: Test play is present', () => {
  const tp = testPlay(menuEntries(false, true));
  assert.ok(tp);
  assert.doesNotMatch(tp.name, /alpha/);
});

test('unknown scene id resolves to no scene and entries do not throw', () => {
  assert.equal(sceneById('nope'), undefined);
  assert.equal(sceneById(null), undefined);
  assert.equal(sceneById('raft').id, 'raft');
  assert.doesNotThrow(() => menuEntries(true, false));
});

test('Play comes before Test play, alpha on and off', () => {
  for (const [alpha, debug] of [[true, false], [false, true]]) {
    const keys = menuEntries(alpha, debug).map((e) => e.key);
    assert.deepEqual(keys, ['worldgen', 'play', 'testplay']);
  }
  assert.deepEqual(menuEntries(false, false).map((e) => e.key), ['worldgen', 'play']);
});

test('Play starts the raft scene with orders on; Test play keeps them off', () => {
  const entries = menuEntries(true, false);
  const play = entries.find((e) => e.key === 'play');
  assert.equal(play.href, 'client/?scene=raft&play=1');
  assert.ok(playEnabled(play.href.slice(play.href.indexOf('?'))));
  for (const s of testPlay(entries).scenes) assert.equal(playEnabled(s.href.split('?')[1] ?? ''), false);
});

test('?play=1 turns orders on and nothing else does', () => {
  assert.equal(playEnabled('?scene=raft&play=1'), true);
  assert.equal(playEnabled('?scene=raft'), false);
  assert.equal(playEnabled(''), false);
  assert.equal(playEnabled('?play=0'), false);
});
