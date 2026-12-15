import test from 'node:test';
import assert from 'node:assert/strict';
import { hudModel } from '../hud.js';

const belt = { slots: [null, 'sword', 'hoe', null, null], selected: 1, hands: null, held: 'tool:sword' };

test('hearts for health 0, 1, 19 and 20', () => {
  const hearts = (health) => hudModel({ belt, health, maxHealth: 20 }).hearts;
  assert.deepEqual(hearts(0), { full: 0, half: 0, empty: 10 });
  assert.deepEqual(hearts(1), { full: 0, half: 1, empty: 9 });
  assert.deepEqual(hearts(19), { full: 9, half: 1, empty: 0 });
  assert.deepEqual(hearts(20), { full: 10, half: 0, empty: 0 });
});

test('health outside 0..max is clamped', () => {
  assert.deepEqual(hudModel({ belt, health: 99, maxHealth: 20 }).hearts, { full: 10, half: 0, empty: 0 });
});

test('belt slots, selection and carried item', () => {
  const m = hudModel({ belt: { ...belt, hands: 'seeds' }, health: 20, maxHealth: 20 });
  assert.equal(m.crosshair, true);
  assert.equal(m.selected, 1);
  assert.deepEqual(m.slots.map((s) => s.name), [null, 'sword', 'hoe', null, null]);
  assert.deepEqual(m.slots.map((s) => s.selected), [false, true, false, false, false]);
  assert.equal(m.hands, 'seeds');
});

test('timer reports the phase and seconds left', () => {
  const t = (phase, secondsLeft) => hudModel({ belt, health: 20, maxHealth: 20, phase, secondsLeft }).timer;
  assert.deepEqual(t('gathering', 120), { phase: 'gathering', secondsLeft: 120 });
  assert.deepEqual(t('service', 1), { phase: 'service', secondsLeft: 1 });
});

test('slotView picks frame by selection and icon by item texture', async () => {
  const { slotView, hudScale } = await import('../hud.js');
  const { readFileSync } = await import('node:fs');
  const set = JSON.parse(readFileSync(new URL('../../viewer/textures.json', import.meta.url), 'utf8'));
  assert.deepEqual(slotView(set, 'sword', true), { frame: 'slot_selected', icon: 'sword' });
  assert.deepEqual(slotView(set, 'hoe', false), { frame: 'slot', icon: 'hoe' });
  assert.deepEqual(slotView(set, null, false), { frame: 'slot', icon: null });
  assert.deepEqual(slotView(set, 'no_such_item', true), { frame: 'slot_selected', icon: null });
  const { interfaceScale } = await import('../uipx.js');
  for (const [w, h] of [[0, 0], [100, 50], [390, 844], [1366, 768], [1920, 1080], [3440, 1440]]) {
    assert.ok(Number.isInteger(hudScale(w, h)) && hudScale(w, h) >= 1);
    assert.equal(hudScale(w, h), interfaceScale(w, h));
  }
});

test('digitNames splits a number into digit textures', async () => {
  const { digitNames, heartNames } = await import('../hud.js');
  assert.deepEqual(digitNames(0), ['digit_0']);
  assert.deepEqual(digitNames(7), ['digit_7']);
  assert.deepEqual(digitNames(10), ['digit_1', 'digit_0']);
  assert.deepEqual(digitNames(125), ['digit_1', 'digit_2', 'digit_5']);
  assert.deepEqual(heartNames({ full: 1, half: 1, empty: 1 }), ['heart_full', 'heart_half', 'heart_empty']);
});

// Just enough DOM for mountHud: elements with children and a canvas stub.
function fakeDocument() {
  const make = (tag) => ({
    tag, style: {}, children: [], hidden: false, id: '', className: '', textContent: '',
    append(...kids) { this.children.push(...kids); },
    replaceChildren(...kids) { this.children = kids; },
    getContext: () => ({ putImageData() {}, fillRect() {} }),
  });
  return { body: make('body'), createElement: make };
}

test('mountHud places every element from its hudLayout rectangle', async () => {
  const { mountHud } = await import('../hud.js');
  const { hudLayout } = await import('../hudlayout.js');
  globalThis.ImageData = class { constructor(d, w, h) { Object.assign(this, { data: d, width: w, height: h }); } };
  const grid = (w, h) => Array(h).fill('a'.repeat(w));
  const set = { palette: { a: '#ffffff' }, batches: { ui: { textures: { slot: grid(10, 10), slot_selected: grid(10, 10), sun: grid(8, 8), crosshair: grid(7, 7), panel_c: grid(4, 4), sword: grid(8, 8), font_unknown: grid(5, 7), heart_full: grid(9, 9), heart_half: grid(9, 9), heart_empty: grid(9, 9), ...Object.fromEntries([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((d) => [`digit_${d}`, grid(4, 6)])) } } } };
  const doc = fakeDocument();
  const view = { innerWidth: 800, innerHeight: 450 };
  const hud = mountHud(doc, set, doc.body, view);
  const m = hudModel({ belt: { ...belt, hands: 'sword' }, health: 19, maxHealth: 20, secondsLeft: 42 });
  const px = (r, ox = 0, oy = 0) => ({ left: `${r.x - ox}px`, top: `${r.y - oy}px`, width: `${r.w}px`, height: `${r.h}px` });
  const box = (el) => ({ left: el.style.left, top: el.style.top, width: el.style.width, height: el.style.height });
  for (const size of [[800, 450], [390, 844]]) {
    [view.innerWidth, view.innerHeight] = size;
    hud.update(m);
    const { rects } = hudLayout(m, set, { w: size[0], h: size[1] });
    const [cross, timer, hands, hearts, panelEl, beltEl, handsPanelEl, handsSlotEl] = doc.body.children[1].children;
    assert.deepEqual(box(cross), px(rects.crosshair));
    assert.deepEqual(box(cross.children[0]), px({ ...rects.crosshair, x: 0, y: 0 }));
    assert.deepEqual(box(timer), px(rects.timer));
    assert.deepEqual(timer.children.slice(2).map(box), rects.timer.digits.map((r) => px(r, rects.timer.x, rects.timer.y)));
    assert.deepEqual(box(hands), px(rects.hands));
    assert.equal(hands.children.length, 1);
    assert.deepEqual(box(hands.children[0]), px(rects.hands.label, rects.hands.x, rects.hands.y));
    assert.equal(hands.children[0].width, rects.hands.label.w);
    // The held item is drawn inside its own slot frame, on its own strip.
    assert.deepEqual(box(handsPanelEl), px(rects.handsPanel));
    assert.equal(handsPanelEl.children.length, 1);
    const hs = rects.handsSlot;
    assert.deepEqual(box(handsSlotEl), px(hs));
    assert.deepEqual(handsSlotEl.children.map(box), [px({ ...hs, x: 0, y: 0 }), px(hs.icon, hs.x, hs.y)]);
    assert.deepEqual(box(hearts), px(rects.hearts));
    assert.deepEqual(hearts.children.map(box), rects.heartIcons.map((r) => px(r, rects.hearts.x, rects.hearts.y)));
    assert.deepEqual(box(panelEl), px(rects.beltPanel));
    assert.equal(panelEl.children.length, 1);
    assert.deepEqual(box(beltEl), px(rects.belt));
    assert.deepEqual(beltEl.children.map(box), rects.slots.map((r) => px(r, rects.belt.x, rects.belt.y)));
    // Each slot's frame, icon and number are placed absolutely inside it, not left in the flow.
    assert.match(doc.body.children[0].textContent, /\.slot > \*[^{]*\{ position: absolute; \}/);
    // Each slot ends with its number, inside the frame.
    beltEl.children.forEach((el, i) => assert.deepEqual(box(el.children.at(-1)), px(rects.slotNumbers[i], rects.slots[i].x, rects.slots[i].y)));
  }
});

test('every element mountHud places with left/top is matched by the position: absolute rule', async () => {
  const { mountHud } = await import('../hud.js');
  globalThis.ImageData = class { constructor(d, w, h) { Object.assign(this, { data: d, width: w, height: h }); } };
  const grid = (w, h) => Array(h).fill('a'.repeat(w));
  const set = { palette: { a: '#ffffff' }, batches: { ui: { textures: { slot: grid(10, 10), slot_selected: grid(10, 10), sun: grid(8, 8), crosshair: grid(7, 7), panel_c: grid(4, 4), sword: grid(8, 8), hoe: grid(6, 6), font_unknown: grid(5, 7), heart_full: grid(9, 9), heart_half: grid(9, 9), heart_empty: grid(9, 9), ...Object.fromEntries([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((d) => [`digit_${d}`, grid(4, 6)])) } } } };
  const doc = fakeDocument();
  mountHud(doc, set, doc.body, { innerWidth: 800, innerHeight: 450 }).update(hudModel({ belt: { ...belt, hands: 'sword' }, health: 19, maxHealth: 20, secondsLeft: 42 }));
  const [style, root] = doc.body.children;
  const rule = style.textContent.split('\n').find((l) => /\{ position: absolute; \}/.test(l));
  const selectors = rule.slice(0, rule.indexOf('{')).split(',').map((s) => s.trim());
  // A simple selector: `#id`, `.class`, or either followed by ` > *` for its children.
  const is = (el, sel) => (sel[0] === '#' ? el.id === sel.slice(1) : el.className.split(' ').includes(sel.slice(1)));
  const matched = (el, parent) => selectors.some((s) => (s.endsWith(' > *') ? is(parent, s.slice(0, -4)) : is(el, s)));
  const unmatched = [];
  let placed = 0;
  const walk = (el, parent) => {
    if (el.style.left !== undefined) {
      placed++;
      if (!matched(el, parent)) unmatched.push(`${el.tag}${el.id ? `#${el.id}` : ''} in ${parent.id || parent.className}`);
    }
    el.children.forEach((c) => walk(c, el));
  };
  walk(root, doc.body);
  assert.ok(placed > 20);
  assert.deepEqual(unmatched, []);
});

test('the timer is a panel, then the phase icon, then the digits', async () => {
  const { mountHud } = await import('../hud.js');
  globalThis.ImageData = class { constructor(d, w, h) { Object.assign(this, { data: d, width: w, height: h }); } };
  const grid = (w, h) => Array(h).fill('a'.repeat(w));
  const set = { palette: { a: '#ffffff' }, batches: { ui: { textures: { slot: grid(10, 10), slot_selected: grid(10, 10), sun: grid(8, 8), panel_c: grid(4, 4), ...Object.fromEntries(['heart_full', 'heart_half', 'heart_empty'].map((n) => [n, grid(9, 9)])), ...Object.fromEntries([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((d) => [`digit_${d}`, grid(4, 6)])) } } } };
  const doc = fakeDocument();
  const hud = mountHud(doc, set, doc.body, { innerWidth: 800, innerHeight: 450 });
  hud.update(hudModel({ belt, health: 20, maxHealth: 20, secondsLeft: 42 }));
  const timer = doc.body.children[1].children[1];
  assert.equal(timer.children.length, 4);
  assert.equal(timer.children[0].tag, 'canvas');
});

test('ready is the selected tool while the hands are empty', () => {
  const ready = (b) => hudModel({ belt: { ...belt, ...b }, health: 20, maxHealth: 20 }).ready;
  assert.equal(ready({ selected: 0, held: 'empty' }), null);
  assert.equal(ready({ selected: 2, held: 'tool:hoe' }), 'hoe');
  assert.equal(ready({ selected: 2, hands: 'seeds', held: 'item:seeds' }), null);
});

test('the tools are stowed while the hands are full', () => {
  const stowed = (b) => hudModel({ belt: { ...belt, ...b }, health: 20, maxHealth: 20 }).stowed;
  assert.equal(stowed({ selected: 2, hands: null, held: 'tool:hoe' }), false);
  assert.equal(stowed({ selected: 2, hands: 'seeds', held: 'item:seeds' }), true);
});

test('the hands frame draws the ready tool faded, a carried item opaque, and nothing else only the frame', async () => {
  const { mountHud } = await import('../hud.js');
  const { hudLayout } = await import('../hudlayout.js');
  globalThis.ImageData = class { constructor(d, w, h) { Object.assign(this, { data: d, width: w, height: h }); } };
  const grid = (w, h) => Array(h).fill('a'.repeat(w));
  const set = { palette: { a: '#ffffff' }, batches: { ui: { textures: { slot: grid(10, 10), slot_selected: grid(10, 10), sun: grid(8, 8), crosshair: grid(7, 7), panel_c: grid(4, 4), sword: grid(8, 8), hoe: grid(6, 6), font_unknown: grid(5, 7), heart_full: grid(9, 9), heart_half: grid(9, 9), heart_empty: grid(9, 9), ...Object.fromEntries([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((d) => [`digit_${d}`, grid(4, 6)])) } } } };
  const draw = (b) => {
    const doc = fakeDocument();
    const m = hudModel({ belt: { ...belt, ...b }, health: 20, maxHealth: 20, secondsLeft: 42 });
    mountHud(doc, set, doc.body, { innerWidth: 800, innerHeight: 450 }).update(m);
    const [, , hands, , , , , slot] = doc.body.children[1].children;
    return { hands, slot, hs: hudLayout(m, set, { w: 800, h: 450 }).rects.handsSlot };
  };
  const ready = draw({ selected: 2, held: 'tool:hoe' });
  assert.equal(ready.slot.children.length, 2);
  assert.equal(ready.slot.children[1].style.left, `${ready.hs.icon.x - ready.hs.x}px`);
  assert.ok(Number(ready.slot.children[1].style.opacity) > 0 && Number(ready.slot.children[1].style.opacity) < 1);
  assert.equal(ready.hands.children.length, 0);
  const carried = draw({ hands: 'sword', held: 'item:sword' });
  assert.equal(carried.slot.children.length, 2);
  assert.ok(carried.slot.children[1].style.opacity === undefined || Number(carried.slot.children[1].style.opacity) === 1);
  assert.equal(carried.hands.children.length, 1);
  const none = draw({ selected: 0, held: 'empty' });
  assert.equal(none.slot.children.length, 1);
});

test('every belt slot is dim exactly while stowed, and the selection is unchanged', () => {
  const model = (b) => hudModel({ belt: { ...belt, ...b }, health: 20, maxHealth: 20 });
  const empty = model({ selected: 2, hands: null, held: 'tool:hoe' });
  const full = model({ selected: 2, hands: 'seeds', held: 'item:seeds' });
  assert.deepEqual(empty.slots.map((s) => s.dim), [false, false, false, false, false]);
  assert.deepEqual(full.slots.map((s) => s.dim), [true, true, true, true, true]);
  assert.equal(full.selected, 2);
  assert.deepEqual(full.slots.map((s) => s.selected), empty.slots.map((s) => s.selected));
});

test('while stowed the belt frames and icons are drawn faded; with empty hands they are opaque', async () => {
  const { mountHud } = await import('../hud.js');
  globalThis.ImageData = class { constructor(d, w, h) { Object.assign(this, { data: d, width: w, height: h }); } };
  const grid = (w, h) => Array(h).fill('a'.repeat(w));
  const set = { palette: { a: '#ffffff' }, batches: { ui: { textures: { slot: grid(10, 10), slot_selected: grid(10, 10), sun: grid(8, 8), crosshair: grid(7, 7), panel_c: grid(4, 4), sword: grid(8, 8), hoe: grid(6, 6), font_unknown: grid(5, 7), heart_full: grid(9, 9), heart_half: grid(9, 9), heart_empty: grid(9, 9), ...Object.fromEntries([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((d) => [`digit_${d}`, grid(4, 6)])) } } } };
  const draw = (b) => {
    const doc = fakeDocument();
    mountHud(doc, set, doc.body, { innerWidth: 800, innerHeight: 450 }).update(hudModel({ belt: { ...belt, ...b }, health: 20, maxHealth: 20 }));
    return doc.body.children[1].children[5].children;
  };
  const alpha = (el) => (el.style.opacity === undefined ? 1 : Number(el.style.opacity));
  // Each slot is its frame, its icon if it has one, then its number.
  const art = (slots) => slots.flatMap((el) => el.children.slice(0, -1));
  const stowed = draw({ hands: 'seeds', held: 'item:seeds' });
  assert.ok(stowed[1].className.includes('selected'));
  assert.ok(art(stowed).length > stowed.length);
  for (const el of art(stowed)) assert.ok(alpha(el) > 0 && alpha(el) < 1);
  for (const el of art(draw({ hands: null, held: 'tool:sword' }))) assert.equal(alpha(el), 1);
});

test('the hands frame pulses in proportion to pulse and draws plainly at 0', async () => {
  const { mountHud, pulseStyle } = await import('../hud.js');
  assert.deepEqual(pulseStyle(0), { transform: '', filter: '' });
  const scale = (p) => Number(pulseStyle(p).transform.match(/scale\(([\d.]+)\)/)[1]);
  const bright = (p) => Number(pulseStyle(p).filter.match(/brightness\(([\d.]+)\)/)[1]);
  assert.ok(scale(0.5) > 1 && scale(1) > scale(0.5));
  assert.ok(bright(0.5) > 1 && bright(1) > bright(0.5));
  globalThis.ImageData = class { constructor(d, w, h) { Object.assign(this, { data: d, width: w, height: h }); } };
  const grid = (w, h) => Array(h).fill('a'.repeat(w));
  const set = { palette: { a: '#ffffff' }, batches: { ui: { textures: { slot: grid(10, 10), slot_selected: grid(10, 10), sun: grid(8, 8), panel_c: grid(4, 4), sword: grid(8, 8), ...Object.fromEntries(['heart_full', 'heart_half', 'heart_empty'].map((n) => [n, grid(9, 9)])), ...Object.fromEntries([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((d) => [`digit_${d}`, grid(4, 6)])) } } } };
  const doc = fakeDocument();
  const hud = mountHud(doc, set, doc.body, { innerWidth: 800, innerHeight: 450 });
  const slot = () => doc.body.children[1].children[7];
  const b = { ...belt, hands: 'sword', held: 'item:sword' };
  hud.update(hudModel({ belt: b, health: 20, maxHealth: 20, pulse: 0.5 }));
  assert.equal(slot().style.transform, pulseStyle(0.5).transform);
  assert.equal(slot().style.filter, pulseStyle(0.5).filter);
  hud.update(hudModel({ belt: b, health: 20, maxHealth: 20, pulse: 0 }));
  assert.equal(slot().style.transform, '');
  assert.equal(slot().style.filter, '');
});

test('the message element draws the text and takes its opacity from the model', async () => {
  const { mountHud } = await import('../hud.js');
  globalThis.ImageData = class { constructor(d, w, h) { Object.assign(this, { data: d, width: w, height: h }); } };
  const grid = (w, h) => Array(h).fill('a'.repeat(w));
  const set = { palette: { a: '#ffffff' }, batches: { ui: { textures: { slot: grid(10, 10), slot_selected: grid(10, 10), crosshair: grid(7, 7), panel_c: grid(4, 4), font_unknown: grid(5, 7), heart_full: grid(9, 9), heart_half: grid(9, 9), heart_empty: grid(9, 9) } } } };
  const doc = fakeDocument();
  const hud = mountHud(doc, set, doc.body, { innerWidth: 800, innerHeight: 450 });
  const message = () => doc.body.children[1].children.find((e) => e.id === 'hud-message');
  const model = (text, alpha) => hudModel({ belt, health: 20, maxHealth: 20, message: { text, alpha } });
  hud.update(model('Hi', 0.5));
  assert.equal(message().children.length, 1);
  assert.equal(message().style.opacity, 0.5);
  hud.update(model('Hi', 0.25));
  assert.equal(message().style.opacity, 0.25);
  hud.update(model('', 0));
  assert.equal(message().children.length, 0);
  assert.equal(message().style.opacity, 0);
});

test('hudModel lists open orders in order and drops one when served', () => {
  const m = (open, served = 0) => hudModel({ belt, health: 20, maxHealth: 20, orders: { open, served, asked: 3 } }).orders;
  assert.deepEqual(hudModel({ belt, health: 20, maxHealth: 20 }).orders, { open: [], served: 0, asked: 0 });
  assert.deepEqual(m(['raw_salmon', 'wheat', 'raw_salmon']), { open: ['raw_salmon', 'wheat', 'raw_salmon'], served: 0, asked: 3 });
  assert.deepEqual(m(['raw_salmon', 'raw_salmon'], 1), { open: ['raw_salmon', 'raw_salmon'], served: 1, asked: 3 });
});
