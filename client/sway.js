// Wind sway for cross plants. Pure maths, mirrored by the cutout vertex
// shader in scene.js: a vertex with weight `top` (mesh byte 14, 0..1 once
// normalised) moves sideways by a small sine of time and world position, so a
// plant's base (weight 0) stays planted and its top moves most.

export const SWAY_AMPLITUDE = 0.08; // blocks, at weight 1
export const SWAY_SPEED = 1.6; // radians per second
export const SWAY_WAVE = 0.45; // radians per block
export const TRUNK_SWAY_AMPLITUDE = SWAY_AMPLITUDE / 4; // blocks, trunk lean at weight 1

/** Wave phase (radians, wrapped to one turn) for `nowMs` of frame time; 0 when `reducedMotion`. */
export function swayPhase(nowMs, reducedMotion) {
  return reducedMotion ? 0 : (nowMs / 1000 * SWAY_SPEED) % (2 * Math.PI);
}

/** Wind input `{ dir: [x, z], strength }`: `dir` is a unit vector ([0, 0] for none), `strength` 0..1. */
// Until the wind is queried per frame, callers pass this: the old fixed direction at full strength.
export const FIXED_WIND = { dir: [0.857493, 0.514496], strength: 1 };

/** Share of the amplitude that remains at strength 0; strength 1 gives the whole amplitude. */
export const SWAY_FLOOR = 0.1;

/**
 * The [dir_x, dir_z, factor] cell of a windtexture.js grid (`{ data, origin, cellSize, width }`) holding
 * world (x, z); cells outside the grid take the nearest edge cell, as the shader's clamp does.
 */
export function gridCell(grid, x, z) {
  const at = (v, o) => Math.min(Math.max(Math.floor((v - o) / grid.cellSize), 0), grid.width - 1);
  const i = 3 * (at(z, grid.origin[1]) * grid.width + at(x, grid.origin[0]));
  return [grid.data[i], grid.data[i + 1], grid.data[i + 2]];
}

/**
 * [dx, dz] offset in blocks of a vertex at world (x, z) with weight 0..1 at wave `phase`. Without `cell` it
 * leans along `wind.dir` at `wind.strength`; with a `gridCell` it leans along the cell's direction at the
 * frame strength times the cell's factor (capped at 1).
 */
export function swayOffset(weight, x, z, phase, wind, amplitude = SWAY_AMPLITUDE, cell = null) {
  const [dx, dz] = cell ? [cell[0], cell[1]] : wind.dir;
  const strength = cell ? Math.min(Math.max(wind.strength * cell[2], 0), 1) : wind.strength;
  const scale = SWAY_FLOOR + (1 - SWAY_FLOOR) * strength;
  const a = amplitude * weight * scale * Math.sin(phase + (x * dx + z * dz) * SWAY_WAVE);
  return [a * dx, a * dz];
}

/** [dx, dz] trunk lean in blocks of a log vertex at world (x, z) with weight 0..1: the plant wave, smaller. */
export function trunkLean(weight, x, z, phase, wind, cell = null) {
  return swayOffset(weight, x, z, phase, wind, TRUNK_SWAY_AMPLITUDE, cell);
}
