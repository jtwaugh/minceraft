//! Empty-hands interact on a raft chest opens its slot view, and picking a
//! slot withdraws it: docs/design/cooking-stations.md Phase C, section 7.2
//! (withdraw) and section 8 (`item_taken`).

use game::chests::{slot_count_from_data, LevelSupply};
use game::commands::default_registry;
use game::events::GameEvent;
use game::input::TickInput;
use game::items::ItemInstance;
use game::replay::{replay, Recorder, Recording};
use game::scene::{raft_scene, RaftScene};
use game::walk::Walker;
use terrain::Block;

fn idle() -> TickInput {
    TickInput::default()
}

fn beef() -> ItemInstance {
    ItemInstance {
        item: "raw_beef".into(),
    }
}

fn aim(w: &Walker, at: [f64; 3]) -> TickInput {
    let eye = w.eye(1.0);
    let d = [0, 1, 2].map(|i| at[i] - eye[i]);
    TickInput {
        yaw: d[0].atan2(-d[2]) as f32,
        pitch: d[1].atan2(d[0].hypot(d[2])) as f32,
        ..idle()
    }
}

/// The rest cell of the first raft block of kind `block`.
fn first(scene: &RaftScene, block: Block) -> [i32; 3] {
    scene
        .cells
        .iter()
        .copied()
        .find(|&[x, y, z]| {
            let i = scene.raft.index(
                (x - scene.raft.x0) as u32,
                y as u32,
                (z - scene.raft.z0) as u32,
            );
            scene.raft.blocks[i] == block as u8
        })
        .expect("the block on the raft")
}

/// Interact aimed at the top of the raft cell `cell`, at the raft's pose now.
fn press(w: &mut Walker, cell: [i32; 3]) {
    let o = w.raft_offset(1.0);
    let at = [0, 1, 2].map(|i| f64::from(cell[i]) + o[i] + [0.5, 0.99, 0.5][i]);
    let a = aim(w, at);
    w.tick(&a);
    w.tick(&TickInput {
        interact: true,
        ..a
    });
}

/// Stand on the deck beside `cell`, carrying beef if `carrying`.
fn stand_beside(w: &mut Walker, scene: &RaftScene, cell: [i32; 3], carrying: bool) {
    let dz = if scene.cells.contains(&[cell[0], cell[1] - 1, cell[2] - 1]) {
        -1
    } else {
        1
    };
    let o = w.raft_offset(1.0);
    w.teleport([
        f64::from(cell[0]) + 0.5 + o[0],
        f64::from(cell[1]) + o[1],
        f64::from(cell[2] + dz) + 0.5 + o[2],
    ]);
    for _ in 0..20 {
        w.tick(&idle());
    }
    if carrying {
        let feet = w.player().pos;
        w.spawn_item(beef(), feet);
        for _ in 0..40 {
            w.tick(&idle());
        }
        let at = w.items().iter().next().expect("the item").pos;
        let a = aim(w, [at[0], at[1] + 0.1, at[2]]);
        w.tick(&a);
        w.tick(&TickInput {
            secondary: true,
            ..a
        });
        assert_eq!(w.hands(), Some(&beef()));
    }
}

/// A raft-scene walker whose first chest was stocked with two beef and a
/// leather at tick 0, and that chest's cell.
fn stocked() -> (Walker, RaftScene, [i32; 3]) {
    let scene = raft_scene();
    let mut w = Walker::in_raft_scene(scene.clone()).unwrap();
    w.set_supplies(vec![
        LevelSupply {
            item: "raw_beef".into(),
            count: 2,
            chest: 0,
        },
        LevelSupply {
            item: "leather".into(),
            count: 1,
            chest: 0,
        },
    ]);
    w.tick(&idle());
    let cell = w.chest_items()[0].0;
    (w, scene, cell)
}

#[test]
fn empty_hands_open_a_stocked_chest_and_list_its_slots() {
    let (mut w, scene, cell) = stocked();
    assert_eq!(w.open_chest(), None);
    assert!(w.open_chest_slots().is_empty());
    let stored = w.chest_items();
    stand_beside(&mut w, &scene, cell, false);
    press(&mut w, cell);
    assert_eq!(w.open_chest(), Some(cell));

    let mut expected = vec![None; slot_count_from_data().unwrap()];
    expected[0] = Some("raw_beef".to_string());
    expected[1] = Some("raw_beef".to_string());
    expected[2] = Some("leather".to_string());
    assert_eq!(w.open_chest_slots(), expected);
    // Nothing is withdrawn, and the sim keeps ticking with the view open.
    assert_eq!(w.hands(), None);
    assert_eq!(w.chest_items(), stored);
    for _ in 0..20 {
        w.tick(&idle());
    }
    assert_eq!(w.open_chest(), Some(cell));

    w.close_chest();
    assert_eq!(w.open_chest(), None);
    assert!(w.open_chest_slots().is_empty());
}

/// A raft-scene walker with `raw_beef`, `leather` and `feather` deposited
/// in that order into its first chest, standing beside it with the chest
/// view open, and the chest's cell.
fn three_deposited() -> (Walker, [i32; 3]) {
    let scene = raft_scene();
    let cell = first(&scene, Block::Chest);
    let mut w = Walker::in_raft_scene(scene.clone()).unwrap();
    w.set_supplies(Vec::new());
    w.set_commands(default_registry().unwrap());
    stand_beside(&mut w, &scene, cell, false);
    for item in ["raw_beef", "leather", "feather"] {
        w.submit_command(&format!("give item {item}"));
        w.tick(&idle());
        assert_eq!(w.hands().map(|h| h.item.as_str()), Some(item));
        press(&mut w, cell);
        assert_eq!(w.hands(), None);
    }
    press(&mut w, cell);
    assert_eq!(w.open_chest(), Some(cell));
    w.drain_events();
    (w, cell)
}

fn pick(slot: u8) -> TickInput {
    TickInput {
        chest_slot: Some(slot),
        ..idle()
    }
}

#[test]
fn picking_slot_1_takes_the_second_item_and_closes_the_view() {
    let (mut w, cell) = three_deposited();
    w.tick(&pick(1));
    assert_eq!(w.hands().map(|h| h.item.as_str()), Some("leather"));
    assert_eq!(w.open_chest(), None);
    let mut left = w.chest_items();
    left.sort();
    assert_eq!(
        left,
        vec![
            (cell, "feather".to_string()),
            (cell, "raw_beef".to_string())
        ]
    );
    let taken: Vec<_> = w
        .drain_events()
        .into_iter()
        .filter(|e| matches!(e, GameEvent::ItemTaken { .. }))
        .collect();
    assert_eq!(
        taken,
        vec![GameEvent::ItemTaken {
            item: "leather".into(),
            chest: cell,
            slot: 1,
        }]
    );
    // Slot 1 is empty and the others kept their places.
    press(&mut w, cell);
    assert_eq!(w.open_chest(), None, "carrying stores, it does not open");
    assert_eq!(w.hands(), None);
    press(&mut w, cell);
    let slots = w.open_chest_slots();
    assert_eq!(slots[0].as_deref(), Some("raw_beef"));
    assert_eq!(slots[1].as_deref(), Some("leather"));
    assert_eq!(slots[2].as_deref(), Some("feather"));
}

#[test]
fn an_empty_or_out_of_range_slot_does_nothing_and_close_takes_nothing() {
    let (mut w, cell) = three_deposited();
    let before = w.open_chest_slots();
    for slot in [5, 200] {
        w.tick(&pick(slot));
        assert_eq!(w.open_chest(), Some(cell));
        assert_eq!(w.hands(), None);
        assert_eq!(w.open_chest_slots(), before);
    }
    w.tick(&TickInput {
        chest_close: true,
        ..idle()
    });
    assert_eq!(w.open_chest(), None);
    assert_eq!(w.hands(), None);
    let stored = w.chest_items().len();
    assert_eq!(stored, 3);
    assert!(!w
        .drain_events()
        .iter()
        .any(|e| matches!(e, GameEvent::ItemTaken { .. })));
    // With the view closed a pick does nothing.
    w.tick(&pick(0));
    assert_eq!(w.hands(), None);
    assert_eq!(w.chest_items().len(), 3);
}

#[test]
fn a_replay_that_withdraws_is_deterministic() {
    let mut rec = Recorder::new();
    let (mut w, _) = three_deposited();
    rec.step(&mut w, &idle(), &[]);
    rec.step(&mut w, &pick(1), &[]);
    rec.step(&mut w, &idle(), &[]);
    assert_eq!(w.hands().map(|h| h.item.as_str()), Some("leather"));
    let text = rec.finish(&w).to_text();
    assert!(text.contains("chest=1}"));
    let parsed = Recording::parse(&text).unwrap();
    let hashes: Vec<u64> = (0..2)
        .map(|_| {
            let (mut r, _) = three_deposited();
            replay(&parsed, &mut r).unwrap();
            assert_eq!(r.hands().map(|h| h.item.as_str()), Some("leather"));
            r.world_hash()
        })
        .collect();
    assert_eq!(hashes[0], hashes[1]);
    assert_eq!(hashes[0], w.world_hash());
}

#[test]
fn empty_hands_on_a_counter_open_nothing() {
    let scene = raft_scene();
    let cell = first(&scene, Block::Counter);
    let mut w = Walker::in_raft_scene(scene.clone()).unwrap();
    w.set_supplies(Vec::new());
    stand_beside(&mut w, &scene, cell, false);
    press(&mut w, cell);
    assert_eq!(w.open_chest(), None);
}

#[test]
fn carrying_onto_a_chest_stores_and_does_not_open_it() {
    let (mut w, scene, cell) = stocked();
    stand_beside(&mut w, &scene, cell, true);
    press(&mut w, cell);
    assert_eq!(w.hands(), None);
    assert_eq!(w.open_chest(), None);
    let beef = w
        .chest_items()
        .iter()
        .filter(|(_, i)| i == "raw_beef")
        .count();
    assert_eq!(beef, 3);
}
