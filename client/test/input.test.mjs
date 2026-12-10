// Feeds scripted DOM-style events through client/input.js into the real wasm
// sampler and checks the resulting TickInputs. Needs ./build.sh first.
// Run: node --test client/test/input.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, InputSampler } from '../pkg/game_web.js';
import { attachInput } from '../input.js';

initSync({ module: readFileSync(new URL('../pkg/game_web_bg.wasm', import.meta.url)) });

// Minimal EventTarget stand-ins for the canvas, document and window.
function target(extra = {}) {
  const t = new EventTarget();
  return Object.assign(t, extra);
}

function setup(debug = true, sampler = new InputSampler()) {
  const canvas = target({
    locks: 0,
    requestPointerLock() {
      this.locks++;
    },
  });
  const document = target({
    pointerLockElement: null,
    exits: 0,
    exitPointerLock() {
      this.exits++;
    },
  });
  const window = target();
  const input = attachInput({ sampler, canvas, document, window, debug });
  const fire = (t, type, props = {}) => {
    const e = Object.assign(new Event(type, { cancelable: true }), props);
    t.dispatchEvent(e);
    return e;
  };
  const lock = () => {
    fire(canvas, 'click');
    document.pointerLockElement = canvas;
    fire(document, 'pointerlockchange');
  };
  const unlock = () => {
    document.pointerLockElement = null;
    fire(document, 'pointerlockchange');
  };
  return { canvas, document, window, input, fire, lock, unlock };
}

test('click requests pointer lock; nothing is sampled before it', () => {
  const s = setup();
  s.fire(s.document, 'keydown', { code: 'KeyW', repeat: false });
  s.fire(s.document, 'mousedown', { button: 0 });
  assert.equal(s.input.tick().move_forward, 0);
  assert.equal(s.input.tick().primary, false);
  s.lock();
  assert.equal(s.canvas.locks, 1);
  assert.equal(s.input.locked, true);
});

test('keys, buttons and wheel become TickInput fields', () => {
  const s = setup();
  s.lock();
  s.fire(s.document, 'keydown', { code: 'KeyW', repeat: false });
  s.fire(s.document, 'keydown', { code: 'KeyW', repeat: true });
  s.fire(s.document, 'keydown', { code: 'KeyA', repeat: false });
  s.fire(s.document, 'keydown', { code: 'Space', repeat: false });
  s.fire(s.document, 'keydown', { code: 'ShiftLeft', repeat: false });
  s.fire(s.document, 'keydown', { code: 'KeyE', repeat: false });
  s.fire(s.document, 'keydown', { code: 'KeyQ', repeat: false });
  s.fire(s.document, 'mousedown', { button: 2 });
  s.fire(s.document, 'keydown', { code: 'Digit2', repeat: false });
  let t = s.input.tick();
  assert.deepEqual(
    [t.move_forward, t.move_strafe, t.jump, t.sneak, t.interact, t.drop],
    [1, -1, true, true, true, true],
  );
  assert.deepEqual([t.secondary, t.secondary_held, t.primary, t.tool_slot], [true, true, false, 1]);
  s.fire(s.document, 'mouseup', { button: 2 });
  s.fire(s.document, 'keyup', { code: 'KeyW' });
  s.fire(s.document, 'wheel', { deltaY: 100 });
  t = s.input.tick();
  assert.deepEqual([t.move_forward, t.secondary, t.secondary_held, t.tool_slot], [0, false, false, 2]);
  assert.equal(s.input.tick().tool_slot, null);
});

test('chest picks and closes queued on the sampler reach one tick, -1 as null', () => {
  const sampler = new InputSampler();
  const s = setup(true, sampler);
  let t = s.input.tick();
  assert.deepEqual([t.chest_slot, t.chest_close], [null, false]);
  sampler.pick_chest_slot(3);
  sampler.pick_chest_slot(1);
  sampler.close_chest();
  t = s.input.tick();
  assert.deepEqual([t.chest_slot, t.chest_close], [1, true]);
  t = s.input.tick();
  assert.deepEqual([t.chest_slot, t.chest_close], [null, false]);
  assert.equal(t.tool_slot, null);
});

test('a click between two ticks is not lost and acts once', () => {
  const s = setup();
  s.lock();
  s.fire(s.document, 'mousedown', { button: 0 });
  s.fire(s.document, 'mouseup', { button: 0 });
  assert.equal(s.input.tick().primary, true);
  assert.equal(s.input.tick().primary, false);
});

test('look is live every frame and read at the tick boundary', () => {
  const s = setup();
  s.lock();
  s.fire(s.document, 'mousemove', { movementX: 100, movementY: 0 });
  const a = s.input.look();
  s.fire(s.document, 'mousemove', { movementX: 100, movementY: -1e6 });
  const b = s.input.look();
  assert.ok(b.yaw > a.yaw);
  assert.ok(Math.abs(b.pitch - Math.PI / 2) < 1e-6);
  const t = s.input.tick();
  assert.equal(t.yaw, b.yaw);
  assert.equal(t.pitch, b.pitch);
});

test('releasing the pointer or blurring clears held inputs', () => {
  const s = setup();
  s.lock();
  s.fire(s.document, 'keydown', { code: 'KeyW', repeat: false });
  s.fire(s.document, 'keydown', { code: 'Space', repeat: false });
  s.fire(s.document, 'mousedown', { button: 2 });
  s.unlock();
  let t = s.input.tick();
  assert.deepEqual([t.move_forward, t.jump, t.secondary_held], [0, false, false]);
  s.lock();
  s.fire(s.document, 'keydown', { code: 'KeyD', repeat: false });
  s.fire(s.window, 'blur');
  t = s.input.tick();
  assert.equal(t.move_strafe, 0);
});

test('detach removes the listeners', () => {
  const s = setup();
  s.lock();
  s.input.detach();
  s.fire(s.document, 'keydown', { code: 'KeyW', repeat: false });
  assert.equal(s.input.tick().move_forward, 0);
});

const key = (s, code) => s.fire(s.document, 'keydown', { code, repeat: false });

test('Backquote with debug on opens the console, releasing held W and the pointer', () => {
  const s = setup();
  s.lock();
  key(s, 'KeyW');
  key(s, 'Backquote');
  assert.equal(s.input.console, true);
  assert.equal(s.document.exits, 1);
  assert.equal(s.input.tick().move_forward, 0);
});

test('Backquote with debug off does nothing', () => {
  const s = setup(false);
  s.lock();
  key(s, 'KeyW');
  key(s, 'Backquote');
  assert.equal(s.input.console, false);
  assert.equal(s.input.tick().move_forward, 1);
});

test('Backquote needs a locked pointer', () => {
  const s = setup();
  key(s, 'Backquote');
  assert.equal(s.input.console, false);
});

test('key, mouse and wheel events are not sampled in console mode', () => {
  const s = setup();
  s.lock();
  key(s, 'Backquote');
  s.unlock();
  key(s, 'KeyW');
  s.fire(s.document, 'mousedown', { button: 0 });
  s.fire(s.document, 'mousemove', { movementX: 50, movementY: 0 });
  s.fire(s.document, 'wheel', { deltaY: 100 });
  const t = s.input.tick();
  assert.deepEqual([t.move_forward, t.primary, t.yaw, t.tool_slot], [0, false, 0, null]);
});

test('closing after submit relocks the pointer; plain close does not', () => {
  const s = setup();
  s.lock();
  key(s, 'Backquote');
  s.input.closeConsole();
  assert.equal(s.input.console, false);
  assert.equal(s.canvas.locks, 1); // only the first click
  s.lock();
  key(s, 'Backquote');
  s.input.closeConsole({ submitted: true });
  assert.equal(s.canvas.locks, 2);
});

test('Tab opens the inventory without debug, releasing held W and the pointer', () => {
  const s = setup(false);
  s.lock();
  key(s, 'KeyW');
  key(s, 'Tab');
  assert.equal(s.input.inventory, true);
  assert.equal(s.document.exits, 1);
  assert.equal(s.input.tick().move_forward, 0);
});

test('Tab needs a locked pointer and a closed console', () => {
  const s = setup();
  key(s, 'Tab');
  assert.equal(s.input.inventory, false);
  s.lock();
  key(s, 'Backquote');
  key(s, 'Tab');
  assert.equal(s.input.inventory, false);
});

test('Tab closes and relocks; Escape closes without relocking', () => {
  const s = setup();
  s.lock();
  key(s, 'Tab');
  s.unlock();
  key(s, 'Tab');
  assert.equal(s.input.inventory, false);
  assert.equal(s.canvas.locks, 2); // the click, then the close
  s.lock(); // clicks once more
  key(s, 'Tab');
  s.unlock();
  key(s, 'Escape');
  assert.equal(s.input.inventory, false);
  assert.equal(s.canvas.locks, 3);
});

test('chest mode drops held keys and the pointer, ignores input, a pick queues the slot and relocks', () => {
  const s = setup();
  s.lock();
  s.fire(s.document, 'keydown', { code: 'KeyW', repeat: false });
  s.input.openChest();
  assert.equal(s.input.chest, true);
  assert.equal(s.document.exits, 1);
  s.fire(s.document, 'keydown', { code: 'KeyA', repeat: false });
  s.fire(s.document, 'mousemove', { movementX: 40, movementY: 0 });
  s.fire(s.document, 'mousedown', { button: 0 });
  s.fire(s.document, 'keydown', { code: 'Backquote', repeat: false });
  assert.equal(s.input.console, false);
  const before = s.canvas.locks;
  s.input.chestPick(2);
  assert.equal(s.input.chest, false);
  assert.equal(s.canvas.locks, before + 1);
  const t = s.input.tick();
  assert.deepEqual([t.move_forward, t.move_strafe, t.primary, t.chest_slot, t.chest_close], [0, 0, false, 2, false]);
  assert.equal(s.input.look().yaw, 0);
});

test('Escape closes the chest view, queuing chest_close and leaving the pointer free', () => {
  const s = setup();
  s.lock();
  s.input.openChest();
  const before = s.canvas.locks;
  s.fire(s.document, 'keydown', { code: 'Escape' });
  assert.equal(s.input.chest, false);
  assert.equal(s.canvas.locks, before);
  assert.equal(s.input.tick().chest_close, true);
});
