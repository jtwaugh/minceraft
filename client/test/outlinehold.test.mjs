// The selection outline's hold (docs/design/action-feedback.md Phase C): the
// model in outlinehold.js, and the controller keeping the previous frame's box
// as `state.outline` after an acted-on event.
// Run: node --test client/test/outlinehold.test.mjs (needs ./build.sh first)
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, message_templates } from '../pkg/game_web.js';
import { createOutlineHold } from '../outlinehold.js';
import { reportedBy } from '../message.js';
import { createController } from '../controller.js';

initSync({ module: readFileSync(new URL('../pkg/game_web_bg.wasm', import.meta.url)) });
const templates = message_templates();
const HOLD = templates.outline_hold_ticks;
const reported = reportedBy(templates);

const BOX = [3, 64, -2, 4, 65, -1];
const aim = (box, kind = 'block') => ({ kind, box, pos: null, face: null, id: null, primary: null, secondary: null, last: null });
const PICKUP = 'item_picked_up item=seeds player=0';

const hold = () => createOutlineHold({ holdTicks: HOLD, reported });

test('reportedBy names the message line\'s events and refusal reasons, nothing else', () => {
  for (const line of ['item_picked_up item=seeds player=0', 'block_tilled position=4,63,5 from=grass to=farmland', 'crop_planted position=4,64,5 crop=wheat', 'crop_harvested position=4,64,5 crop=wheat yields=wheat,seeds', 'foraged position=4,64,5 yields=berries', 'action_refused action=use reason=too_far', 'action_refused action=swing reason=tools_stowed']) {
    assert.ok(reported(line), line);
  }
  for (const line of ['swing player=0 tool=hoe', 'forage_missed position=1,64,1', 'entered_water player=0', 'action_refused action=use reason=unknown']) {
    assert.ok(!reported(line), line);
  }
});

test('an acted-on event holds the previous frame\'s box and kind for outline_hold_ticks ticks, then clears', () => {
  const h = hold();
  assert.equal(h.view(), null);
  h.feed([PICKUP], 1, aim(BOX, 'entity'));
  assert.deepEqual(h.view(), { box: BOX, kind: 'entity' });
  h.feed([], HOLD - 1, aim(null, 'none')); // the item is gone, the live aim has no box
  assert.deepEqual(h.view(), { box: BOX, kind: 'entity' });
  h.feed([], 1, aim(null, 'none'));
  assert.equal(h.view(), null);
  h.feed([], 5, aim(null, 'none'));
  assert.equal(h.view(), null);
});

test('a second acted-on event replaces the box and restarts the hold', () => {
  const h = hold();
  h.feed([PICKUP], 1, aim(BOX, 'entity'));
  h.feed([], HOLD - 2, aim([0, 0, 0, 1, 1, 1]));
  h.feed(['block_tilled position=0,63,0 from=grass to=farmland'], 1, aim([0, 63, 0, 1, 64, 1]));
  assert.deepEqual(h.view(), { box: [0, 63, 0, 1, 64, 1], kind: 'block' });
  h.feed([], HOLD - 1, aim(null, 'none'));
  assert.deepEqual(h.view(), { box: [0, 63, 0, 1, 64, 1], kind: 'block' });
  h.feed([], 1, aim(null, 'none'));
  assert.equal(h.view(), null);
});

test('swings, misses and frames without an acted-on event start no hold', () => {
  const h = hold();
  for (const line of ['swing player=0 tool=hoe', 'forage_missed position=1,64,1', 'entered_water player=0']) {
    h.feed([line], 1, aim(BOX));
    assert.equal(h.view(), null, line);
  }
  h.feed([], 1, aim(BOX));
  assert.equal(h.view(), null);
  h.feed([PICKUP], 1, aim(BOX, 'entity'));
  h.feed(['swing player=0 tool=hoe'], 1, aim(null, 'none'));
  assert.deepEqual(h.view(), { box: BOX, kind: 'entity' }, 'an ignored event neither restarts nor clears the hold');
});

test('an acted-on event with no box to hold (a refusal aimed at nothing) leaves the hold as it is', () => {
  const h = hold();
  h.feed(['action_refused action=use reason=too_far'], 1, aim(null, 'none'));
  assert.equal(h.view(), null);
  h.feed([PICKUP], 1, aim(BOX, 'entity'));
  h.feed(['action_refused action=use reason=too_far'], 1, aim(null, 'none'));
  assert.deepEqual(h.view(), { box: BOX, kind: 'entity' });
  h.feed([], null, undefined);
  assert.deepEqual(h.view(), { box: BOX, kind: 'entity' });
});

// A walk aiming at an entity with `box` (aimAt) or at nothing (aimNothing), whose events are `pending`, drained once per frame.
function fakeWalk() {
  const w = {
    kind: 0, box: [], pending: [],
    aimAt(box) { w.kind = 2; w.box = box; },
    aimNothing() { w.kind = 0; w.box = []; },
    target: () => [w.kind, 7, 0, 0, 0],
    has_world: () => true, tick() {}, eye: () => [0, 65, 0], feet: () => [0, 63.4, 0], teleport() {},
    dead: () => false, chest_open: () => [], chest_open_slots: () => [], chest_refused: () => false,
    sprinting: () => false, liquid_at: () => false, health: () => 20, max_health: () => 20,
    phase: () => 'gathering', phase_seconds_left: () => 0, paused: () => false, open_order_names: () => [], orders_served: () => 0, orders_asked: () => 0, day_result_served: () => 0, day_result_asked: () => 0, day_result_seconds_left: () => 0,
    drain_events: () => w.pending.splice(0),
    target_box: () => w.box, preview_rule: () => -1, last_rule: () => -1, rule_action: () => '',
    belt_len: () => 0, selected_slot: () => 0, hands: () => '', held: () => 'empty', swing_phase: () => 0, use_phase: () => 0,
    station_progress: () => [], station_progress_names: () => [],
    bobber: () => [], fish: () => [], fish_species: () => [], fish_lured: () => [],
    time_of_day: () => 0.25, day_ticks: () => 24000, day_frozen: () => true, sun_dir_at: () => [0, 1, 0], daylight_at: () => 1,
  };
  return w;
}

function controller({ messages = templates } = {}) {
  const walk = fakeWalk();
  const input = { locked: true, console: false, inventory: false, chest: false, dead: false, setDead() {}, look: () => ({ yaw: 0, pitch: 0 }), drain: () => ({}) };
  const clock = { alpha: 1, advance: (dt) => Math.round(dt * 20) };
  const c = createController({ input, walk, fly: { eye: () => [0, 0, 0], teleport() {} }, clock, document: new EventTarget(), messages });
  return { c, walk, frame: (ticks = 1) => c.frame(ticks / 20) };
}

test('after a pickup frame, state.outline is the box aimed at the frame before while the live aim is empty', () => {
  const { c, walk, frame } = controller();
  walk.aimAt(BOX);
  frame();
  assert.deepEqual(c.state.aim.box, BOX);
  assert.equal(c.state.outline, null);
  walk.pending.push(PICKUP); // the press lands: the item is gone and the aim with it
  walk.aimNothing();
  frame();
  assert.equal(c.state.aim.box, null);
  assert.deepEqual(c.state.outline, { box: BOX, kind: 'entity' });
  frame(HOLD - 1);
  assert.deepEqual(c.state.outline, { box: BOX, kind: 'entity' });
  frame();
  assert.equal(c.state.outline, null);
});

test('a swing starts no hold, and without messages the outline stays null', () => {
  const { c, walk, frame } = controller();
  walk.aimAt(BOX);
  frame();
  walk.pending.push('swing player=0 tool=hoe');
  frame();
  assert.equal(c.state.outline, null);

  const bare = controller({ messages: null });
  bare.walk.aimAt(BOX);
  bare.frame();
  bare.walk.pending.push(PICKUP);
  bare.frame();
  assert.equal(bare.c.state.outline, null);
  assert.equal(bare.c.state.hud.message.text, '');
});
