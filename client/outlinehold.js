// The selection outline's hold (docs/design/action-feedback.md section 2, Phase
// C): after an action, the box the player acted on stays outlined for a few
// ticks, even when the target is gone (a picked-up item) or the aim has moved
// on. Pure, no DOM, like message.js; controller.js feeds it and scene.js draws.
//
//   const h = createOutlineHold({ holdTicks, reported });
//     holdTicks  ticks to keep the box: message_templates().outline_hold_ticks
//     reported   (line) -> whether the message line reports the event (message.js reportedBy),
//                so the acted-on events are the message line's, not a second list
//   h.feed(events, ticks, prevAim)  this frame's `name key=value ...` events, the ticks it ran,
//                                   and the previous frame's aim (overlay.js readAim), whose box
//                                   is what the player saw when the press landed
//   h.view() -> { box, kind } | null  the held box and its aim kind, null when nothing is held
//
// A reported event on a frame whose previous aim had a box starts (or restarts)
// the hold; it clears once holdTicks have run. A reported event with no box to
// hold (a `too_far` refusal aims at nothing) leaves the hold as it is. Swings,
// misses and unreported events never start one.

export function createOutlineHold({ holdTicks, reported }) {
  let held = null, age = 0;
  return {
    feed(events, ticks, prevAim) {
      if (prevAim?.box && events.some(reported)) {
        held = { box: prevAim.box, kind: prevAim.kind };
        age = 0;
      } else if (held) {
        age += ticks;
        if (age >= holdTicks) held = null;
      }
    },
    view() {
      return held;
    },
  };
}
