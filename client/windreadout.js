// One debug-overlay line for the wind at the player (docs/design/wind.md Phase B).
//   formatWind(dx, dz, strength) -> "wind NE 3.2 b/s (gust 0.45)"
//     dx, dz: wind vector in blocks per second, +x east, +z south
//     strength: 0..1; calm (zero vector) prints "wind calm" with no direction
//   formatWind(dx, dz, strength, roughness, multiplier) appends " R 0.62 x0.71"
//     (docs/design/biome-roughness-wind.md Phase A); omitted, the line is unchanged
//   formatWind(..., exposure, shelter, turn) appends " E 1.05 S 0.90 T +0.12"
//     (docs/design/terrain-wind-shelter.md Phase B): the exposure and shelter
//     factors and the channel turn (the sine of the turn angle, signed, positive
//     when the wind turns from +x toward +z); omitted, the line is unchanged

const POINTS = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'];

// Compass point the wind blows toward.
function compass(dx, dz) {
  const turns = Math.atan2(dx, -dz) / (2 * Math.PI); // 0 north, clockwise
  return POINTS[Math.round(((turns % 1) + 1) * 8) % 8];
}

const fixed = (v, digits) => (Number.isFinite(v) ? v : 0).toFixed(digits);
const signed = (v, digits) => (Number.isFinite(v) && v < 0 ? '' : '+') + fixed(v, digits);

export function formatWind(dx, dz, strength, roughness, multiplier, exposure, shelter, turn) {
  const speed = Math.hypot(dx, dz);
  const gust = fixed(strength, 2);
  const ground = roughness === undefined && multiplier === undefined ? '' : ` R ${fixed(roughness, 2)} x${fixed(multiplier, 2)}`;
  const terrain = exposure === undefined && shelter === undefined && turn === undefined
    ? ''
    : ` E ${fixed(exposure, 2)} S ${fixed(shelter, 2)} T ${signed(turn, 2)}`;
  if (!(speed > 0)) return `wind calm 0.0 b/s (gust ${gust})${ground}${terrain}`;
  return `wind ${compass(dx, dz)} ${speed.toFixed(1)} b/s (gust ${gust})${ground}${terrain}`;
}
