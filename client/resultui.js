// DOM result panel (docs/design/first-service.md Phase A, section 2 Result): a
// nine-slice panel showing "Orders served: S of A" for the finished day. It has
// no button, takes no pointer events and is never dismissed by the player. The
// model is pure for Node tests.
//
//   resultModel({ served, asked, secondsLeft }) -> { visible, lines }
//   mountResult(document, set, parent, view) -> { update(model) }

import { panelImage, PANEL_TEXELS } from './inventoryui.js';
import { interfaceScale } from './uipx.js';
import { drawString } from './font.js';
import { PALETTE } from './uistyle.js';

export function resultModel({ served = 0, asked = 0, secondsLeft = 0 } = {}) {
  const visible = secondsLeft > 0;
  return { visible, lines: visible ? [`Orders served: ${served} of ${asked}`] : [] };
}

const CSS = `
#result { position: fixed; inset: 0; display: flex; align-items: flex-start; justify-content: center; pointer-events: none; color: ${PALETTE.text}; image-rendering: pixelated; }
#result[hidden] { display: none; }
#result-panel { box-sizing: border-box; border-style: solid; border-image-slice: ${PANEL_TEXELS}; border-image-repeat: stretch; image-rendering: pixelated; display: flex; flex-direction: column; align-items: center; pointer-events: none; }
#result canvas { display: block; }
`;

export function mountResult(document, set, parent = document.body, view = globalThis) {
  const style = document.createElement('style');
  style.textContent = CSS;
  const root = document.createElement('div');
  root.id = 'result';
  root.hidden = true;
  const panel = document.createElement('div');
  panel.id = 'result-panel';
  root.append(panel);
  parent.append(style, root);
  let last = '';
  return {
    update(model) {
      root.hidden = !model.visible;
      if (!model.visible) return;
      const scale = interfaceScale(view.innerWidth, view.innerHeight), pad = 3 * scale;
      const key = `${view.innerWidth}x${view.innerHeight}|${model.lines.join('\n')}`;
      if (key === last) return;
      last = key;
      root.style.paddingTop = `${8 * scale}px`;
      panel.style.borderImageSource = `url(${panelImage(document, set)})`;
      panel.style.borderWidth = `${PANEL_TEXELS * scale}px`;
      panel.style.padding = `${pad}px`;
      panel.style.gap = `${pad}px`;
      panel.replaceChildren(...model.lines.map((text) => {
        const el = document.createElement('div');
        el.setAttribute('aria-label', text);
        el.append(drawString(set, text, scale, document));
        return el;
      }));
    },
  };
}
