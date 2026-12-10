// The per-cell terrain wind grid around the player (docs/design/terrain-wind-shelter.md
// Phase B). GL-free: the grid origin snaps to whole cells, so the grid is
// world-aligned and scrolls by whole cells, and a world cell's value never
// changes as the player moves. Upload and the shader are elsewhere.

export const FLOATS_PER_CELL = 3; // [dir_x, dir_z, factor]

/** `wind` is a wasm `Wind`. */
export function createWindTexture(wind) {
  const cellSize = wind.terrain_cell_size();
  const width = wind.terrain_grid_width();
  const data = new Float32Array(width * width * FLOATS_PER_CELL);
  const neutral = new Float32Array(data.length);
  for (let i = 2; i < neutral.length; i += FLOATS_PER_CELL) neutral[i] = 1;
  return {
    /**
     * Refill the grid for a player at world (x, y, z), `y` the eye height,
     * at `ticks` (sim `tick + alpha`). Returns { data, origin: [x, z] world
     * block coordinates of the grid's corner (a multiple of cellSize), cellSize,
     * width }; `data` is reused and holds `width * width` cells row-major,
     * cell (i, k) at `3 * (k * width + i)`. Under `reducedMotion` every cell
     * is neutral: zero direction, factor 1.
     */
    update(x, y, z, ticks, reducedMotion) {
      const half = Math.floor(width / 2);
      const cx = Math.floor(x / cellSize) - half;
      const cz = Math.floor(z / cellSize) - half;
      data.set(reducedMotion ? neutral : wind.terrain_grid(cx, cz, width, y, ticks));
      return { data, origin: [cx * cellSize, cz * cellSize], cellSize, width };
    },
  };
}
