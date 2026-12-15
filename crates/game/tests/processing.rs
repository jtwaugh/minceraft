//! Station processing counts exactly the data's work and ticks, and neither
//! swell nor raft travel changes it: docs/design/cooking-stations.md Phase D,
//! sections 4.2 and 4.3.

use game::events::GameEvent;
use game::input::TickInput;
use game::items::ItemInstance;
use game::recipes::{Mode, Recipes};
use game::scene::{raft_scene, RaftScene};
use game::walk::Walker;
use terrain::Block;

fn idle() -> TickInput {
    TickInput::default()
}

fn item(name: &str) -> ItemInstance {
    ItemInstance { item: name.into() }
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

/// The rest cell of the first `block` on the raft.
fn find(scene: &RaftScene, block: Block) -> [i32; 3] {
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
        .expect("the station on the raft")
}

/// One press (`secondary` for the knife, else interact) aimed at the top of
/// the raft cell `cell`, at the raft's pose now.
fn press(w: &mut Walker, cell: [i32; 3], secondary: bool) {
    let o = w.raft_offset(1.0);
    let at = [0, 1, 2].map(|i| f64::from(cell[i]) + o[i] + [0.5, 0.99, 0.5][i]);
    let a = aim(w, at);
    w.tick(&a);
    w.tick(&TickInput {
        secondary,
        interact: !secondary,
        ..a
    });
}

/// Stand on the deck beside `cell` at the raft's pose now.
fn stand_beside(w: &mut Walker, scene: &RaftScene, cell: [i32; 3]) {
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
}

/// Board the helm, drive straight (the aim helpers ignore heading) for `ticks` ticks, and step off.
fn travel(w: &mut Walker, scene: &RaftScene, ticks: usize) {
    let [hx, hy, hz] = scene.helm;
    w.teleport([
        f64::from(hx) + 0.5,
        f64::from(hy) + 1.0,
        f64::from(hz) + 0.5,
    ]);
    for _ in 0..10 {
        w.tick(&idle());
    }
    let board = TickInput {
        interact: true,
        ..idle()
    };
    w.tick(&board);
    assert!(w.driving());
    for _ in 0..ticks {
        w.tick(&TickInput {
            move_forward: 1.0,
            ..idle()
        });
    }
    w.tick(&board);
    assert!(!w.driving());
    // Let the raft coast to a stop so aim and press see the same pose.
    for _ in 0..600 {
        w.tick(&idle());
    }
}

fn processed(w: &mut Walker) -> usize {
    w.drain_events()
        .iter()
        .filter(|e| matches!(e, GameEvent::ItemProcessed { .. }))
        .count()
}

fn work_count() -> u32 {
    match Recipes::shipped()
        .lookup("butcher_block", "raw_salmon")
        .unwrap()
        .mode
    {
        Mode::Work(n) => n,
        Mode::Timed(_) => panic!("work recipe"),
    }
}

fn timed_count() -> u32 {
    match Recipes::shipped()
        .lookup("griddle", "rice_grains")
        .unwrap()
        .mode
    {
        Mode::Timed(n) => n,
        Mode::Work(_) => panic!("timed recipe"),
    }
}

/// A walker that has put `name` down on the first `block` on the raft.
fn loaded(block: Block, name: &str) -> (Walker, RaftScene, [i32; 3]) {
    let scene = raft_scene();
    let cell = find(&scene, block);
    let mut w = Walker::in_raft_scene(scene.clone()).unwrap();
    w.set_supplies(Vec::new());
    w.player_state_mut().stow_tool("knife".into());
    w.player_state_mut().select(4);
    stand_beside(&mut w, &scene, cell);
    w.player_state_mut().hands = Some(item(name));
    press(&mut w, cell, false);
    assert_eq!(w.hands(), None);
    assert_eq!(w.station_items(), vec![(cell, name.to_string())]);
    (w, scene, cell)
}

#[test]
fn slicing_takes_exactly_the_data_work_count_even_across_travel() {
    let work = work_count();
    let (mut w, scene, cell) = loaded(Block::ButcherBlock, "raw_salmon");
    w.drain_events();
    for n in 1..=work {
        assert_eq!(w.station_items()[0].1, "raw_salmon", "before press {n}");
        press(&mut w, cell, true);
        let done = processed(&mut w);
        assert_eq!(done, usize::from(n == work), "press {n}");
        if n + 1 < work {
            travel(&mut w, &scene, 300);
            stand_beside(&mut w, &scene, cell);
        }
    }
    assert_eq!(w.station_items(), vec![(cell, "salmon_slices".to_string())]);
    // More presses change nothing.
    press(&mut w, cell, true);
    assert_eq!(w.station_items()[0].1, "salmon_slices");
    assert_eq!(processed(&mut w), 0);
}

#[derive(Default)]
struct Log {
    seen: usize,
    trace: Vec<(String, usize)>,
    hashes: Vec<u64>,
}

impl Log {
    fn record(&mut self, w: &mut Walker) {
        self.seen += processed(w);
        self.trace.push((w.station_items()[0].1.clone(), self.seen));
        self.hashes.push(w.world_hash());
    }
}

/// Per tick after the put-down: the item on the griddle and the number of
/// `ItemProcessed` events so far, with the world hash if `travelling`.
fn cook(travelling: bool) -> (Vec<(String, usize)>, Vec<u64>) {
    let (mut w, scene, cell) = loaded(Block::Griddle, "rice_grains");
    let ticks = timed_count() as usize;
    let total = ticks + 100;
    let mut log = Log {
        seen: processed(&mut w),
        ..Log::default()
    };
    if travelling {
        let [hx, hy, hz] = scene.helm;
        w.teleport([
            f64::from(hx) + 0.5,
            f64::from(hy) + 1.0,
            f64::from(hz) + 0.5,
        ]);
        let board = TickInput {
            interact: true,
            ..idle()
        };
        for _ in 0..10 {
            w.tick(&idle());
            log.record(&mut w);
        }
        w.tick(&board);
        log.record(&mut w);
        while log.trace.len() < total {
            let t = log.trace.len();
            w.tick(&TickInput {
                move_forward: 1.0,
                move_strafe: if (t / 40) % 2 == 1 { 1.0 } else { 0.0 },
                ..idle()
            });
            log.record(&mut w);
        }
        assert!(w.driving());
        assert_ne!(w.raft_offset(1.0), [0.0; 3]);
    } else {
        while log.trace.len() < total {
            w.tick(&idle());
            log.record(&mut w);
        }
    }
    assert_eq!(w.station_items()[0].0, cell);
    (log.trace, log.hashes)
}

#[test]
fn griddle_cooks_on_exactly_the_data_tick_and_never_changes_after() {
    let ticks = timed_count() as usize;
    let (trace, _) = cook(false);
    for (i, (name, count)) in trace.iter().enumerate() {
        let n = i + 1;
        if n < ticks {
            assert_eq!((name.as_str(), *count), ("rice_grains", 0), "tick {n}");
        } else {
            assert_eq!((name.as_str(), *count), ("cooked_rice", 1), "tick {n}");
        }
    }
}

#[test]
fn progress_is_the_same_whether_or_not_the_raft_sways_and_travels() {
    let (still, _) = cook(false);
    let (moving, hashes) = cook(true);
    let (again, hashes_again) = cook(true);
    assert_eq!(still, moving);
    assert_eq!(moving, again);
    assert_eq!(hashes, hashes_again);
}
