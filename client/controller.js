// The client's per-frame sim step, apart from WebGL so it runs in Node: the
// clock turns frame time into ticks, each tick drains one sampled input into
// the walking player or the debug fly camera, and the frame's view is the
// interpolated eye plus this frame's look (docs/design/basic-gameplay.md 2.2).
// F swaps walking and flying while the pointer is locked, keeping the position.
//
//   const c = createController({ input, walk, fly, clock, document, flying });
//   c.frame(dtSeconds, snow?)  -> { ticks, alpha, eye, yaw, pitch, fov, flying, aim, outline, belt, hud, underwater, events }
//                          (aim and belt as in overlay.js; the walking player's, stale while flying)
//   c.submitConsole(line)  queue the line on the walk, close the console, relock the pointer
//   c.closeConsole()       close the console without submitting; the pointer stays unlocked
//   state.inventory        true while the inventory view is open; the sim ticks on with neutral input
//   state.chest            null, or { cell, slots, refused } while a chest view is open (walk.chest_open); slots are item
//                          names, null when empty; refused is true while a full chest is refusing a deposit (shake). Input is dropped and the sim ticks on, as for the inventory
//   state.result           the finished day's panel (resultui.js resultModel) plus `served`, `asked`, `secondsLeft`, read from the walk's day_result_* each frame
//   state.dead             true while the player is dead (walk.dead()); input is dropped and ignored
//   c.respawn()            while dead, queue the `respawn` command on the walk, leave the death mode and
//                          ask for the pointer again; does nothing while alive
//   c.detach()          remove the F listener
//
// `fov` is the vertical field of view in degrees. It starts at `sprintFov.base` (look.fov_degrees) and,
// while the walking player sprints, eases toward base + `sprintFov.extra` and back, covering `extra`
// degrees per `sprintFov.seconds` of frame time (SPEC Sprinting, Camera). Flying never widens it.
//
// `hud` is hudModel (hud.js) for the walking player, filled from the belt and health.
// A belt selection change while carrying starts the hands-frame pulse: `hud.pulse` is 1
// on that frame and falls linearly to 0 over PULSE_SECONDS of frame time.
// `hud.message` is the message line (message.js) fed this frame's events, from
// `messages` (game-web's message_templates()); without them it stays empty.
//
// `outline` is the outline hold (outlinehold.js): { box, kind } of the aim from the
// frame before an acted-on event (one the message line reports), kept for
// `messages.outline_hold_ticks` ticks, else null. Without `messages` it stays null.
//
// `events` is the sim's events since the previous frame (every tick of this one),
// oldest first, as `name key=value ...` strings; each is delivered once.
//
// `particles` is the live particle list (particles.js: a burst per `forage_missed` event,
// a splash on `fish_bite`, a wake behind each lured fish (readFish),
// and flakes off snowy foliage when `frame` gets `snow` ({ cells, wind }: snowOnFoliage cells
// and the windstate.js frame { dir, strength, phase }, null while motion is reduced)), `particleCount` its length; scene.js only draws it.
//
// `underwater` is whether the drawn eye is in a water cell, in either mode;
// scene.js switches the fog and tint on it.
//
// With `stream` ({ budget }) the walk is a Walk.streamed world: each frame the
// controller feeds the sim's load and unload events to a stream (stream.js)
// centred on the eye, and `state.regions` is { mesh, free, remesh, loaded, freed, pending,
// chunks, centre }: regions to mesh and to free this frame, meshed regions to mesh again
// (edited ones, plus one stale neighbour on a frame that meshes nothing new; none of them
// in `mesh`), how many are meshed now, how
// many have been freed so far, how many wait for the budget, and how many the sim
// loaded since the previous frame. While flying the
// sim is not ticked, so the walk's feet follow the fly camera whenever it enters
// a new region; otherwise nothing would load ahead of it.
//
// client/test/scripts/*.input drive this through the DSL in client/test/dsl.mjs.

import { stepWalk } from './walk.js';
import { readAim, readBelt, readBobber, readFish } from './overlay.js';
import { hudModel } from './hud.js';
import { resultModel } from './resultui.js';
import { createMessage, reportedBy } from './message.js';
import { createOutlineHold } from './outlinehold.js';
import { createStream, regionOf } from './stream.js';
import { createParticles } from './particles.js';
import { readStationProgress } from './itemmodel.js';
import { readDay } from './daylook.js';

const PULSE_SECONDS = 0.4;

export function createController({ input, walk, fly, clock, document, flying = false, stream = null, sprintFov = { base: 70, extra: 0, seconds: 1 }, messages = null }) {
  const regions = stream && createStream(stream);
  let followed = null;
  const state = { flying, inventory: false, chest: null, dead: false, ticks: 0, alpha: 0, eye: [0, 0, 0], yaw: 0, pitch: 0, fov: sprintFov.base, aim: null, outline: null, belt: null, hud: null, underwater: false, day: null, events: [], particles: [], particleCount: 0 };
  const particles = createParticles();
  const message = messages && createMessage(messages);
  const outline = messages && createOutlineHold({ holdTicks: messages.outline_hold_ticks, reported: reportedBy(messages) });

  const onKey = (e) => {
    if (e.code !== 'KeyF' || e.repeat || !input.locked || input.console || input.inventory || input.chest) return;
    const eyeNow = walk.eye(1), feet = walk.feet();
    if (state.flying) {
      const [x, y, z] = fly.eye(1);
      walk.teleport(x, y - (eyeNow[1] - feet[1]), z);
    } else {
      fly.teleport(eyeNow[0], eyeNow[1], eyeNow[2]);
    }
    state.flying = !state.flying;
  };
  document.addEventListener('keydown', onKey);

  let respawning = false; // respawn queued, the sim has not yet run it
  let freed = 0;
  let simChest = false; // the sim had a chest open last frame, so a pick or Escape still pending is not a new open
  let pulseLeft = 0; // seconds of hands-frame pulse left
  const streamRegions = (eye) => {
    const centre = regionOf(eye[0], eye[2]);
    if (state.flying && (followed?.rx !== centre.rx || followed?.rz !== centre.rz)) {
      followed = centre;
      walk.teleport(eye[0], eye[1] - 1.62, eye[2]); // streams around the fly eye
    }
    const events = walk.drain_stream();
    let chunks = 0;
    for (let i = 0; i < events.length; i += 3) if (events[i] === 1) chunks++;
    const { mesh, free, stale } = regions.frame(events, centre);
    freed += free.length;
    const remesh = [];
    for (const r of [...regions.edited(walk.drain_edited_regions()), ...stale]) {
      const same = (m) => m.rx === r.rx && m.rz === r.rz;
      if (!mesh.some(same) && !remesh.some(same)) remesh.push(r);
    }
    return { mesh, free, remesh, loaded: regions.meshed, freed, pending: regions.pending, chunks, centre };
  };

  return {
    state,
    frame(dt, snow = null) {
      if (!walk.dead()) respawning = false;
      const dead = walk.dead() && !respawning;
      if (dead !== input.dead) input.setDead(dead);
      const ticks = clock.advance(dt);
      const alpha = clock.alpha;
      const { yaw, pitch } = input.look();
      let eye; // input.drain() holds no keys while the pointer is unlocked
      if (state.flying) {
        for (let i = 0; i < ticks; i++) {
          const t = input.drain();
          fly.tick(t);
          t.free();
        }
        eye = Array.from(fly.eye(alpha));
      } else {
        eye = stepWalk(walk, ticks, alpha, () => input.drain());
      }
      const openChest = state.flying ? [] : walk.chest_open();
      if (openChest.length && !simChest && !input.chest) input.openChest();
      else if (!openChest.length && input.chest) input.closeChest({ relock: true });
      simChest = openChest.length > 0;
      const chest = openChest.length ? { cell: Array.from(openChest), slots: Array.from(walk.chest_open_slots(), (n) => n || null), refused: walk.chest_refused() } : null;
      if (regions) state.regions = streamRegions(eye);
      const goal = sprintFov.base + (!state.flying && walk.sprinting() ? sprintFov.extra : 0);
      const step = (sprintFov.extra * dt) / sprintFov.seconds;
      const fov = state.fov < goal ? Math.min(goal, state.fov + step) : Math.max(goal, state.fov - step);
      const underwater = walk.liquid_at(eye[0], eye[1], eye[2]);
      const belt = readBelt(walk);
      if (state.belt && belt.selected !== state.belt.selected && belt.hands != null) pulseLeft = PULSE_SECONDS;
      else pulseLeft = Math.max(0, pulseLeft - dt);
      const pulse = pulseLeft / PULSE_SECONDS;
      const events = Array.from(walk.drain_events());
      message?.feed(events, ticks);
      outline?.feed(events, ticks, state.aim); // state.aim is still the previous frame's: what the player saw when pressing
      const hud = hudModel({ belt, health: walk.health(), maxHealth: walk.max_health(), phase: walk.phase(), secondsLeft: walk.phase_seconds_left(), pulse, message: message?.view(), orders: { open: Array.from(walk.open_order_names()), served: walk.orders_served(), asked: walk.orders_asked() } });
      const result = { served: walk.day_result_served(), asked: walk.day_result_asked(), secondsLeft: walk.day_result_seconds_left() };
      particles.spawnMisses(events);
      particles.spawnSplash(events, readBobber(walk)?.pos);
      particles.spawnWake(readFish(walk), dt);
      particles.spawnPuff(readStationProgress(walk).filter((s) => s.station === 'griddle' && s.total > 0 && !s.done).map((s) => s.cell), dt);
      if (snow) particles.spawnSnow(snow.cells, eye, snow.wind, dt);
      particles.update(dt);
      Object.assign(state, { inventory: input.inventory, chest, dead, ticks, alpha, eye, yaw, pitch, fov, aim: readAim(walk, alpha), outline: outline ? outline.view() : null, belt, hud, result: { ...result, ...resultModel(result) }, underwater, day: readDay(walk, alpha), events, particles: particles.list, particleCount: particles.count });
      return state;
    },
    submitConsole(line) {
      if (!input.console) return;
      walk.submit_command(line);
      input.closeConsole({ submitted: true });
    },
    closeConsole() {
      input.closeConsole();
    },
    respawn() {
      if (!input.dead || respawning) return;
      respawning = true;
      walk.submit_command('respawn');
      input.setDead(false);
      input.requestLock();
    },
    detach() {
      document.removeEventListener('keydown', onKey);
    },
  };
}
