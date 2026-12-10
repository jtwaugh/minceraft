---
title: First service (orders, serving, a day's result)
status: accepted
scope: game
source: "#2409"
superseded_by: ""
phases:
  A: todo
  B: todo
---

## Current state

Checked against `master` (1de3d52).

- **Phase clock.** `crates/game/src/phase.rs` and `data/phases.toml` alternate gathering and service (120 s each) from tick 0, as a pure function of the tick. There is no day counter and no round-start event; the fish spawner derives the gathering-start edge from `clock.at(tick)` (`fish_spawner.rs:95`) and chest restock does the same in `walk.rs`. The HUD shows phase and seconds left (`client/hud.js`).
- **Raft deck.** `data/structures/raft_start.toml` is 5 by 2 by 5 with two `chest`, two `counter`, a `plate_rack`, a `butcher_block` and a `griddle` (palette letters `C N R B G`). There is no serving hatch block in `data/blocks.toml`.
- **Stations.** `crates/game/src/stations.rs` and `data/stations.toml` list `counter`, `butcher_block`, `griddle`, `chest` and `plate_rack`. `data/interactions.toml` has `held = "any_item"`, `button = "interact"`, `target = "block:station"` (`put_down`), `block:chest` (`store`) and `empty` + `block:station` (`take`). A hatch that takes what is carried needs a new rule above these, or a new station entry plus a new action (`serve`).
- **Items.** `data/items.toml` has `raw_salmon`, `raw_tuna`, `raw_mackerel`, `raw_squid`, `wheat`, `raw_beef`, `raw_pork`, `raw_chicken`, `leather`, `feather`, `seeds` and two flowers, so Phase A can order today's items. `data/fish.toml` ships `mackerel`, `salmon` and `tuna`; fishing and the rod exist (`crates/game/src/fishing.rs`, `data/fishing.toml`).
- **Events.** `crates/game/src/events.rs` has `GameEvent` with `ItemStored` and `ChestRestocked`. `order_opened`, `order_served` and `day_ended` do not exist.
- **RNG.** `crates/game/src/rng.rs` is the seedable sim PRNG; `Walk` holds named streams seeded from constants (`harvest_rng`, `spawn_rng`, `walk.rs`). There is no order stream.
- **Menu.** `client/scenes.js` holds `SCENES`, `ALPHA` and `menuEntries(alpha, debug)`, which returns World gen and, when alpha, "Test play (alpha)" with a scene picker. There is no "Play" entry and no notion of orders being on or off. `client/menu.js` and `client/test/menu.test.mjs` cover it.
- **Result panel and order HUD.** None. The client has `client/panel.js`, `client/overlay.js`, `client/hud.js` and `client/hudlayout.js` to build on; `client/deathui.js` is an existing full-screen panel.
- **Not built:** everything in this idea. `data/recipes.toml` does not exist (cooking-stations Phases D and E are `todo`), so Phase B cannot start yet.

## Reconciliation notes

1. **"Added to `raft_start`" fits the existing deck.** The deck is already full of stations (`raft_start.toml` rows). The hatch needs a free deck cell on an edge (for example row 1 or 3, which are empty). Suggest the author's "fixed" hatch is a cell of a new block `serving_hatch` (new id in `data/blocks.toml`, art `serving_hatch_top/side`, drawn in `art/tools/draw_7_12.py` and listed in `art/PROMPT.md`), added to `data/stations.toml` with `surface = false`. Changing `raft_start` touches raft mask tests in `crates/layout/src/raft_tests.rs` and `structure_tests.rs`.
2. **Interact rule and the carrying no-op.** basic-gameplay section 6 makes interact while carrying a no-op unless a station is targeted; cooking-stations extended it to stations. The hatch is a station, so the rule is consistent. Add `held = "any_item"`, `button = "interact"`, `target = "block:serving_hatch"`, `action = "serve"` above the generic `put_down` rule (first match wins), as the chest rule does. Both Phase A and Phase B use this; only the check inside the action changes (item matches an order, then plate matches an order).
3. **Orders are keyed per anchorage, not per hatch.** Rule 3 asks for a list keyed so each village can get its own later. There is no anchorage id in the sim yet; `data/levels/v0.toml` has `id = "v0"` and one anchorage. Suggest keying by the level id (`BTreeMap<String, Vec<Order>>`, not a bare `Vec`), so the later villages idea changes the key, not the shape. Use an ordered map so the world hash and replay stay deterministic.
4. **Determinism and the RNG stream.** "Orders come from the sim RNG" needs its own seeded stream next to `harvest_rng` and `spawn_rng` in `Walk`, with its own seed constant. Sharing `spawn_rng` would change fish and animal spawns whenever orders are drawn, and so change replays. Draw once at the start of each service phase, using the service-start edge from `PhaseClock::at` (same pattern as `fish_spawner.rs:95`), never from wall time. Orders (open list, served count, asked count) join the state that goes into the world hash, as station contents did in PR #2128. Draws are by weight from `data/orders.toml`, in table order, so they are stable.
5. **Day counter.** "Then the next day starts" and `day_ended` need a clock edge at the end of service. `PhaseClock` has none; detect it as the tick where service becomes gathering, as the restock does. This overlaps the day-night cycle: `docs/design/day-night-cycle.md` keeps its own day length independent of the phase clock (#1758). Here "day" means one gathering plus one service (as in fish-and-fishing #1608), not the sun's day. Say so in the data file's comment so the two meanings are not mixed.
6. **Phase A data and `raw_*` names.** `raw_salmon`, `raw_mackerel` and `wheat` exist; `data/orders.toml` must validate every name against `data/items.toml` (a `DataFile` entry in `data_error.rs`, as `phases.toml` does) and reject non-positive weights and `count < 1`. Phase A's "catches a salmon" script needs a salmon to be catchable in the raft scene; `salmon` needs `temp_max = 0.55` (`data/fish.toml`) and the flat raft scene may not satisfy it. Suggest the script catches whatever the data allows (a `give raw_salmon` console command exists as in cooking-stations note 7), or the test uses `give`, and a separate fishing script stays as is.
7. **Hatch and the plate in Phase B.** Phase B says the hatch takes a plate. `plate` is not an item until cooking-stations Phase E, and `data/recipes.toml` `[[dish]]` entries are the order list's source. Phase B's dependency "Phases D and E" is correct. Keep Phase B planned only after cooking-stations Phase E is `done`; the planner will see its `todo` header.
8. **Events table.** Add `order_opened` (order, anchorage), `order_served` (order, item) and `day_ended` (served, asked) to basic-gameplay section 11 by the docs updater, and to `crates/game/src/events.rs` with a case in `crates/game/tests/events.rs`. This doc does not edit basic-gameplay.
9. **Play entry in the menu.** "Play" above "Test play (alpha)" and "starts the raft scene with orders on" means a new menu entry whose href is `client/?scene=raft&play=1` (or similar) and a way for `client/scene.js` to tell the sim orders are on. `menuEntries` stays a pure function, so Phase A extends its tests in `client/test/scenes.test.mjs` and `menu.test.mjs`. Test play's raft scene keeps orders off, so existing input scripts do not change. `ALPHA` and the root-menu doc say Test play moves to debug mode once there is a real play mode; this idea adds the first play entry but not that move. Note it, do not do it here.
10. **Invariants.** Nothing touches `crates/terrain`, so world output is unchanged and no_std holds. Orders live in `crates/game` (std allowed), with exports in `crates/game-web` and a client panel and HUD list; report wasm size in the PRs. Data is in `data/orders.toml`, per "data lives in `data/*.toml`" (note: `build.rs` reads only terrain data; the game crates load their own files with `include_str!`, as `phase.rs` does).
11. **`[manual check]` criteria.** "Playable start to finish" and "find out whether the loop is fun" are the maintainer's judgment. Measurable proxy: the Phase A input script. The HUD icons and the result panel's look are visual; tests `expect` order counts, the open list and `served`/`asked` numbers exposed in client state, per CLAUDE.md "Testing the client".
12. **Overlap with other docs.** `cooking-stations.md` owns stations, plates and dishes (Phase B here depends on its D and E). `villages-and-villagers.md` owns villagers; ordering and walking to the raft are explicitly later there, and this idea is the stand-in. `basic-gameplay.md` owns events and the phase clock. `fish-and-fishing.md` supplies salmon and mackerel. `root-menu.md` owns the menu. `action-feedback.md` owns the feedback line used for "why not served"; check it when building. No conflicts beyond notes 1, 3 and 9.
13. **`[external]` items.** None.
14. **Phase sizing.** Phase A is several tickets (data and loader, sim orders and the service edge, hatch block and art, serve action, events, HUD list, result panel, menu entry, input script).

## Mince Raft: First service (orders, serving, a day's result) (author's text)

Status: idea
Scope: game

Nothing in the game asks the player for anything yet. You can fish, farm, hunt
and put things on counters, but no one orders food, nothing can be served and a
day ends with no result. This idea adds the smallest version of that: during
the service phase, orders appear, you hand over the thing that was ordered, and
the day ends with a tally. It is deliberately small and plain. Its job is to
let the maintainer play one full day and find out whether the loop is fun.

All numbers are this game's own and live in data. Nothing here is Beta
behaviour and nothing goes in SPEC.md.

## 1. Rules

1. One loop, playable start to finish in the raft scene: gather, (cook,) serve,
   see the result.
2. Phase A must not wait for cooking. Orders are for items that can already be
   gathered today (`raw_salmon`, `raw_mackerel`, `wheat`, ...). Dishes replace
   them in Phase B, when recipes and plates exist.
3. Serving happens from the raft. The customer is a fixed serving hatch block
   on the raft deck, with no villagers walking yet. The raft will later move
   between villages, one per anchorage, and serve each village's villagers, so
   orders belong to the anchorage the raft is at, not to the hatch: keep the
   order list keyed so a later idea can give each village its own.
4. An unserved order costs nothing in this idea. The tally is the only result.
5. The sim stays deterministic: orders come from the sim RNG.

## 2. Want

- **Orders.** At the start of each service phase the sim draws N orders
  (data, default 3) from an order list in data (a new `data/orders.toml`:
  what can be ordered, with weights). The HUD lists the open orders as icons.
- **Serving hatch.** A new station block on the raft deck, added to
  `raft_start`. Interact while carrying, targeting the hatch, serves what is
  carried. If it matches an open order, that order closes and the item is
  consumed. If not, nothing happens and the action-feedback line says why.
- **Result.** When the service phase ends, a panel shows orders served out of
  orders asked, then the next day starts. No money, no upgrades, no fail state.
- **Events.** `order_opened`, `order_served`, `day_ended { served, asked }`.
- **Play mode.** The root menu gets a "Play" entry that starts the raft scene
  with orders on, above "Test play (alpha)".

## 3. Phases

**A. Orders for gathered items.** Section 2, with orders drawn from items that
exist today. Depends on nothing unbuilt. Done when an input script starts the
raft scene, catches a salmon, serves it at the hatch during service and ends
the day with `served = 1`; a wrong item is refused; two runs with the same
seed and input give the same orders.

> **Reconciler:** "Catches a salmon" is `[manual check]`-adjacent: whether the raft scene's water can yield a salmon depends on `data/fish.toml` (note 6). The measurable version is to put a `raw_salmon` in hand through the console `give` or the DSL, then serve it; a fishing script is a separate test. "Two runs give the same orders" needs the dedicated RNG stream (note 4).

**B. Orders for dishes.** Orders are drawn from the dishes in
`data/recipes.toml`, and the hatch takes a plate. Depends on cooking stations
Phases D (processing) and E (plates and dishes). Done when an input script
catches a salmon, slices it, plates it, serves the sashimi and ends the day
with `served = 1`.

> **Reconciler:** Both dependencies are `todo` in `cooking-stations.md` (Phase C is also still open), so the planner should not plan Phase B until they are `done`. Same salmon note as Phase A: use `give` or the level supplies for the raw salmon.

## 4. Open questions (author's)

1. Do orders arrive all at once at the start of service (proposed), or one at
   a time through the phase?

## Open questions

1. **Order arrival.** (author's question 1)
   - A. All N at the start of service (proposed; simplest, one draw, one edge).
   - B. One at a time through the phase, on a data interval; needs a per-tick timer and a rule for orders still open when service ends.
2. **What happens to orders still open when service ends?** The author says an unserved order costs nothing. Options:
   - A. They count in `asked` and are dropped (suggested).
   - B. They carry over to the next day, which changes `asked` and needs a cap.
3. **Where does the hatch go on the deck?** (note 1)
   - A. A new block `serving_hatch`, placed in an empty `raft_start` cell (suggested).
   - B. Reuse `counter` with a tag in the structure file, avoiding a new block and art, but the hatch would be indistinguishable on screen.
4. **Is the result panel dismissed by the player, or does it time out?** The next day's gathering starts on the clock edge regardless. Options: A) a fixed on-screen time shown over the new day (suggested); B) a key press, with the sim paused (conflicts with the clock being a pure function of the tick).
