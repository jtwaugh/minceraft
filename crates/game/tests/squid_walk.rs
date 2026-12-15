//! A squid is hit like a fish: Phase E of docs/design/fish-and-fishing.md
//! (sections 2.1, 3.2 and 4.5), through `Walker::tick`.
//!
//! A `Walker` on a flat stone floor aims at a squid (or a mackerel) placed in
//! front of it and clicks, with the sword or an empty hand.

use game::events::GameEvent;
use game::input::TickInput;
use game::targeting::{EntityId, Target};
use game::walk::Walker;
use terrain::{Block, Region, HEIGHT};

/// Top stone layer of the floor; the player stands at `y = TOP + 1`.
const TOP: u32 = 3;
const SIZE: u32 = 16;
const SWORD_SLOT: u8 = 1;
const STOCK: u32 = 10;

fn floor() -> Region {
    let mut r = Region {
        blocks: Vec::new(),
        width: SIZE,
        depth: SIZE,
        height: HEIGHT as u32,
        x0: -8,
        z0: -8,
    };
    let mut blocks = vec![0u8; SIZE as usize * SIZE as usize * HEIGHT];
    for z in 0..SIZE {
        for x in 0..SIZE {
            for y in 0..=TOP {
                blocks[r.index(x, y, z)] = Block::Stone as u8;
            }
        }
    }
    r.blocks = blocks;
    r
}

/// A settled walker with a known fish stock and `species` just in front of
/// it, aimed at.
fn facing(species: &str) -> (Walker, EntityId) {
    let mut w = Walker::new([0.5, 5.0, 0.5]).unwrap();
    w.add_region(floor());
    for _ in 0..40 {
        w.tick(&TickInput::default());
    }
    w.set_fish_stock(STOCK);
    let id = w.spawn_fish(species, [0.5, 4.6, -2.0], 0.0).unwrap();
    w.tick(&aim(&w, id));
    assert_eq!(w.target(), Target::Entity { id });
    w.drain_events();
    (w, id)
}

/// Look at the middle of fish `id`'s box.
fn aim(w: &Walker, id: EntityId) -> TickInput {
    let f = w.fish().get(id).expect("fish alive");
    let at = [f.pos[0], f.pos[1] + f.box_size[1] / 2.0, f.pos[2]];
    let eye = w.eye(1.0);
    let d = [0, 1, 2].map(|i| at[i] - eye[i]);
    let flat = d[0].hypot(d[2]);
    TickInput {
        yaw: d[0].atan2(-d[2]) as f32,
        pitch: d[1].atan2(flat) as f32,
        ..TickInput::default()
    }
}

fn click(w: &mut Walker, id: EntityId) {
    let input = TickInput {
        primary: true,
        ..aim(w, id)
    };
    w.tick(&input);
}

fn sword_kill(species: &str) -> (Walker, EntityId, Vec<GameEvent>) {
    let (mut w, id) = facing(species);
    w.tick(&TickInput {
        tool_slot: Some(SWORD_SLOT),
        ..aim(&w, id)
    });
    w.drain_events();
    click(&mut w, id);
    let ev = w.drain_events();
    (w, id, ev)
}

fn caught(species: &str, item: &str) -> GameEvent {
    GameEvent::FishCaught {
        player: "player".into(),
        species: species.into(),
        item: item.into(),
        method: "sword".into(),
    }
}

#[test]
fn a_sword_kill_puts_raw_squid_in_the_hands() {
    let (w, id, ev) = sword_kill("squid");
    assert_eq!(w.fish().get(id), None);
    assert!(w.fish().is_empty());
    assert_eq!(w.hands().map(|h| h.item.as_str()), Some("raw_squid"));
    assert!(ev.contains(&caught("squid", "raw_squid")), "{ev:?}");
    assert!(
        ev.contains(&GameEvent::EntityKilled {
            entity: id,
            kind: "squid".into(),
            attacker: "player".into(),
        }),
        "{ev:?}"
    );
}

#[test]
fn a_squid_kill_leaves_the_fish_stock_alone() {
    let (w, _, _) = sword_kill("squid");
    assert_eq!(w.fish_stock(), STOCK);
}

#[test]
fn a_fish_kill_still_lowers_the_effective_stock() {
    // Before the kill: the stock plus the one mackerel in the water.
    let (w, _, ev) = sword_kill("mackerel");
    assert_eq!(w.fish_stock() as usize + w.fish().len(), STOCK as usize);
    assert_eq!(w.hands().map(|h| h.item.as_str()), Some("raw_mackerel"));
    assert!(ev.contains(&caught("mackerel", "raw_mackerel")), "{ev:?}");
}

#[test]
fn a_hit_that_does_not_kill_scatters_the_squid() {
    let (mut w, id) = facing("squid");
    let full = w.fish().get(id).unwrap().health;
    click(&mut w, id);
    let squid = w.fish().get(id).expect("one punch does not kill a squid");
    assert_eq!(squid.health, full - 1);
    assert!(squid.scatter_ticks > 0);
    assert!(w.hands().is_none());
    assert!(w.drain_events().contains(&GameEvent::EntityHurt {
        entity: id,
        attacker: "player".into(),
        damage: 1,
    }));
}

#[test]
fn replays_agree() {
    let run = || {
        let (w, _, _) = sword_kill("squid");
        w.world_hash()
    };
    assert_eq!(run(), run());
}
