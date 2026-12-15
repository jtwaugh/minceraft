// Chest view model (docs/design/cooking-stations.md 7.2): one entry per slot of
// the open chest. Plain data for Node tests; drawing is chestui.js.
//
//   chestModel(set, slots, labelOf) -> [{ name, label, frame, icon }]
//
// `slots` holds item names, null when empty (controller.state.chest.slots).
// An item without a texture still has its label and a null icon.

import { slotView } from './hud.js';

export function chestModel(set, slots, labelOf) {
  return slots.map((name) => ({ name, label: name ? labelOf(name) : null, ...slotView(set, name, false) }));
}
