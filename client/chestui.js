// DOM panel for the chest view (docs/design/cooking-stations.md 7.2): a grid of
// the open chest's slots drawn with the same pieces as the inventory. Shown only
// while controller.state.chest is set; a click on a slot calls `pick(i)`.
// The layout helpers are pure for Node tests.
//
//   chestRows(slotCount, columns) -> ceil(slotCount / columns)
//   chestPanelSize(slotCount, columns, slotW, slotH, pad) -> { w, h } in texels
//   chestSlotAt(x, y, slotCount, columns, slotW, slotH, pad) -> slot index or -1 (x, y in panel texels)
//   mountChest(document, set, parent, view, pick) -> { update(chest) }

import { chestModel } from './chest.js';
import { itemLabel, inventoryScale, PANEL_TEXELS, panelImage } from './inventoryui.js';
import { textureCanvas, textureSize } from './uipx.js';
import { PALETTE } from './uistyle.js';

export const CHEST_COLUMNS = 5;

export function chestRows(slotCount, columns) {
  return Math.ceil(slotCount / columns);
}

/** Panel size in texels: `pad` around and between the slots of a ceil(slots / columns) row grid. */
export function chestPanelSize(slotCount, columns, slotW, slotH, pad) {
  const rows = chestRows(slotCount, columns), cols = Math.min(slotCount, columns);
  return { w: cols * slotW + (cols + 1) * pad, h: rows * slotH + (rows + 1) * pad };
}

/** The slot under a point (texels from the panel's inner top-left), or -1 for padding, gaps and outside. */
export function chestSlotAt(x, y, slotCount, columns, slotW, slotH, pad) {
  const gx = x - pad, gy = y - pad;
  if (gx < 0 || gy < 0) return -1;
  const col = Math.floor(gx / (slotW + pad)), row = Math.floor(gy / (slotH + pad));
  if (gx - col * (slotW + pad) >= slotW || gy - row * (slotH + pad) >= slotH) return -1;
  const i = row * columns + col;
  return col < columns && i < slotCount ? i : -1;
}

const CSS = `
#chest { position: fixed; inset: 0; display: flex; align-items: center; justify-content: center; pointer-events: none; image-rendering: pixelated; color: ${PALETTE.text}; }
#chest[hidden] { display: none; }
#chest-panel { box-sizing: border-box; border-style: solid; border-image-slice: ${PANEL_TEXELS}; border-image-repeat: stretch; image-rendering: pixelated; display: grid; pointer-events: auto; }
#chest-panel.refused { animation: chest-shake 0.2s; }
@keyframes chest-shake { 25% { transform: translateX(-4px); } 75% { transform: translateX(4px); } }
.chest-slot { position: relative; cursor: pointer; }
.chest-slot canvas { position: absolute; left: 0; top: 0; image-rendering: pixelated; }
`;

export function mountChest(document, set, parent = document.body, view = globalThis, pick = () => {}) {
  const style = document.createElement('style');
  style.textContent = CSS;
  const root = document.createElement('div');
  root.id = 'chest';
  root.hidden = true;
  const panel = document.createElement('div');
  panel.id = 'chest-panel';
  root.append(panel);
  parent.append(style, root);
  let last = '';
  return {
    update(chest) {
      root.hidden = !chest;
      panel.classList.toggle('refused', !!chest?.refused);
      if (!chest) return;
      const key = JSON.stringify(chest.slots) + view.innerWidth + 'x' + view.innerHeight;
      if (key === last) return;
      last = key;
      const model = chestModel(set, chest.slots, itemLabel);
      const pad = 3, slot = textureSize(set, 'slot') ?? { w: 10, h: 10 };
      const size = chestPanelSize(model.length, CHEST_COLUMNS, slot.w, slot.h, pad);
      const scale = inventoryScale(view.innerWidth, view.innerHeight);
      const draw = (name) => {
        const c = textureCanvas(set, name, document);
        if (!c) return null;
        const { w, h } = textureSize(set, name);
        c.style.width = `${w * scale}px`;
        c.style.height = `${h * scale}px`;
        return c;
      };
      panel.style.borderImageSource = `url(${panelImage(document, set)})`;
      panel.style.borderWidth = `${PANEL_TEXELS * scale}px`;
      panel.style.padding = `${pad * scale}px`;
      panel.style.gap = `${pad * scale}px`;
      panel.style.gridTemplateColumns = `repeat(${Math.min(model.length, CHEST_COLUMNS)}, ${slot.w * scale}px)`;
      panel.style.width = `${size.w * scale + 2 * PANEL_TEXELS * scale}px`;
      panel.replaceChildren(...model.map((s, i) => {
        const el = document.createElement('div');
        el.className = 'chest-slot';
        el.title = s.label ?? '';
        el.style.height = `${slot.h * scale}px`;
        el.addEventListener('click', () => pick(i));
        const f = draw(s.frame), ic = s.icon && draw(s.icon);
        if (f) el.append(f);
        if (ic) {
          const t = textureSize(set, s.icon);
          ic.style.left = `${Math.floor((slot.w - t.w) / 2) * scale}px`;
          ic.style.top = `${Math.floor((slot.h - t.h) / 2) * scale}px`;
          el.append(ic);
        }
        return el;
      }));
    },
  };
}
