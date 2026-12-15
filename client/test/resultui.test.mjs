// Run: node --test client/test/resultui.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { resultModel, mountResult } from '../resultui.js';

function fakeDocument() {
  const make = (tag) => ({
    tag, style: {}, children: [], listeners: {}, hidden: false, id: '', textContent: '',
    attrs: {},
    setAttribute(k, v) { this.attrs[k] = v; },
    replaceChildren(...kids) { this.children = kids; },
    append(...kids) { this.children.push(...kids); },
    addEventListener(type, fn) { (this.listeners[type] ??= []).push(fn); },
    getContext: () => ({ drawImage() {}, fillRect() {} }),
    toDataURL: () => 'data:,',
  });
  const body = make('body');
  return { body, createElement: make };
}

const cell = Array.from({ length: 6 }, () => '.aa.');
const FONT_SET = {
  palette: { a: '#ffffff' },
  batches: { one: { textures: { font_unknown: cell, font_y: cell, font_r: cell } } },
};

function mount() {
  const document = fakeDocument();
  const view = mountResult(document, FONT_SET, document.body, { innerWidth: 800, innerHeight: 600 });
  const [style, root] = document.body.children;
  return { style, root, view, panel: root.children[0] };
}

test('the model is hidden at 0 seconds left, and below', () => {
  assert.equal(resultModel({ served: 2, asked: 3, secondsLeft: 0 }).visible, false);
  assert.equal(resultModel({ served: 2, asked: 3, secondsLeft: -1 }).visible, false);
  assert.deepEqual(resultModel({ served: 2, asked: 3, secondsLeft: 0 }).lines, []);
});

test('the model shows served of asked while time is left', () => {
  assert.deepEqual(resultModel({ served: 1, asked: 4, secondsLeft: 0.5 }), { visible: true, lines: ['Orders served: 1 of 4'] });
  assert.equal(resultModel({ served: 0, asked: 0, secondsLeft: 5 }).lines[0], 'Orders served: 0 of 0');
});

test('the mount is hidden until the model is visible, then hidden again', () => {
  const { root, view, panel } = mount();
  assert.equal(root.hidden, true);
  view.update(resultModel({ served: 1, asked: 2, secondsLeft: 3 }));
  assert.equal(root.hidden, false);
  assert.equal(panel.children[0].attrs['aria-label'], 'Orders served: 1 of 2');
  assert.equal(panel.children[0].children[0].tag, 'canvas');
  view.update(resultModel({ served: 1, asked: 2, secondsLeft: 0 }));
  assert.equal(root.hidden, true);
});

test('the text follows the model while visible', () => {
  const { view, panel } = mount();
  view.update(resultModel({ served: 1, asked: 2, secondsLeft: 3 }));
  view.update(resultModel({ served: 2, asked: 2, secondsLeft: 2 }));
  assert.equal(panel.children[0].attrs['aria-label'], 'Orders served: 2 of 2');
});

test('no pointer events and no button, no listeners', () => {
  const { style, root, view } = mount();
  view.update(resultModel({ served: 1, asked: 1, secondsLeft: 1 }));
  assert.match(style.textContent, /#result \{[^}]*pointer-events: none/);
  assert.match(style.textContent, /#result-panel \{[^}]*pointer-events: none/);
  assert.doesNotMatch(style.textContent, /pointer-events: auto/);
  const all = (el) => [el, ...el.children.flatMap((c) => (c.children ? all(c) : [c]))];
  for (const el of all(root)) {
    assert.notEqual(el.tag, 'button');
    assert.deepEqual(el.listeners ?? {}, {});
  }
});
