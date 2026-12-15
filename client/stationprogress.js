// The progress bar above a station with work or cooking in progress, and the
// done tick once it finishes (docs/design/cooking-stations.md 4.4), with no GL.
// Everything is a unit box (barBoxes) scaled and moved in raft-local
// coordinates, then carried by the raft's matrix like items on stations.

import { mulMat4 } from './itemmodel.js';

export const BAR_WIDTH = 0.8; // full length of the bar along the raft's x, in blocks
export const BAR_HEIGHT = 0.08;
export const BAR_DEPTH = 0.08;
export const BAR_LIFT = 0.75; // bar centre above the station's top face (clears the item on it)
export const TICK_SIZE = 0.2; // edge of the done tick's cube
export const TRACK_TINT = [0.15, 0.15, 0.15];
export const FILL_TINT = [0.95, 0.75, 0.2];
export const DONE_TINT = [0.3, 0.9, 0.3];

/** The unit box centred on the origin, untextured (grey, coloured by the draw's tint). */
export function barBoxes() {
  return [{ lo: [-0.5, -0.5, -0.5], size: [1, 1, 1], faces: {} }];
}

/** Fraction of the work done, 0 to 1 (0 when the total is not positive). */
export function fillFraction({ progress, total }) {
  return total > 0 ? Math.min(1, Math.max(0, progress / total)) : 0;
}

// Column-major matrix of a box of `size` [w, h, d] centred on `centre`.
function boxPose(centre, [w, h, d]) {
  return new Float32Array([w, 0, 0, 0, 0, h, 0, 0, 0, 0, d, 0, centre[0], centre[1], centre[2], 1]);
}

/**
 * The boxes to draw for `stations` (readStationProgress): [{ part, model, tint }]
 * with `part` 'track', 'fill' or 'tick'. A station in progress gets a track and
 * a fill from the bar's left end (no fill at 0); a finished one gets a tick; one
 * with no total and not done gets nothing. `raft` is the raft's matrix and
 * `origin` the region's min corner (scene.min), as for stationDraws.
 */
export function stationBars(stations, raft, origin = 0) {
  const out = [];
  for (const s of stations) {
    const cx = s.cell[0] - origin + 0.5, cz = s.cell[2] - origin + 0.5;
    const y = s.cell[1] + 1 + BAR_LIFT;
    const add = (part, centre, size, tint) => out.push({ part, model: mulMat4(raft, boxPose(centre, size)), tint });
    if (s.done) {
      add('tick', [cx, y, cz], [TICK_SIZE, TICK_SIZE, TICK_SIZE], DONE_TINT);
    } else if (s.total > 0) {
      add('track', [cx, y, cz], [BAR_WIDTH, BAR_HEIGHT, BAR_DEPTH], TRACK_TINT);
      const w = BAR_WIDTH * fillFraction(s);
      if (w > 0) add('fill', [cx - (BAR_WIDTH - w) / 2, y, cz], [w, BAR_HEIGHT * 1.2, BAR_DEPTH * 1.2], FILL_TINT);
    }
  }
  return out;
}
