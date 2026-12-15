// Scene list and root menu entries (docs/design/root-menu.md sections 1 and 2).
// Plain data and pure functions: no DOM, no wasm. Adding a scene means adding
// an entry to SCENES; scene.js and the menu both read it from here.

// True while the game is in alpha: Test play is on the main menu. When false,
// Test play shows only with debug mode on.
export const ALPHA = true;

// `id` is the ?scene= value; the open-world scene has none (id: null).
export const SCENES = [
  { id: null, name: 'Open world', description: 'Generated terrain around the seed' },
  { id: 'raft', name: 'Raft', description: 'A raft rocking on a flat sea' },
];

/** The scene for a ?scene= value, or undefined if the id is unknown. */
export function sceneById(id) {
  if (id === null || id === undefined || id === '') return undefined;
  return SCENES.find((s) => s.id === id);
}

/** True when the URL asks for orders on (?play=1, set by the Play menu entry). */
export function playEnabled(search) {
  return new URLSearchParams(search).get('play') === '1';
}

/**
 * Entries for the main menu list. World gen and Play (the raft scene with
 * orders on) are always there; Test play (with its scene picker, orders off)
 * follows Play when `alpha` is on, or when `debug` is on.
 * Each entry is { key, name, href, scenes? }; the "alpha" label is part of
 * Test play's name while the flag is on.
 */
export function menuEntries(alpha, debug) {
  const entries = [{ key: 'worldgen', name: 'World gen', href: 'viewer/' },
    { key: 'play', name: 'Play', href: 'client/?scene=raft&play=1' },
  ];
  if (alpha || debug) {
    entries.push({
      key: 'testplay',
      name: alpha ? 'Test play (alpha)' : 'Test play',
      href: 'client/',
      scenes: SCENES.map((s) => ({
        ...s,
        href: s.id === null ? 'client/' : `client/?scene=${encodeURIComponent(s.id)}`,
      })),
    });
  }
  return entries;
}
