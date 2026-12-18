//! Villages-and-villagers Phase B acceptance (reconciliation notes 8 and 16):
//! the coast over many seeds.
//!
//! The default test runs `QUICK_SEEDS` start seeds. The full 100 are
//! `#[ignore]`d; run them with
//! `cargo test -p layout --release route_coast_tests -- --ignored --nocapture`
//! (it prints the retry counts and median attempts).
//!
//! Measurable definitions for note 16 (read along the right-hand normal of
//! each route segment, every `STEP` blocks, on undecorated terrain, from the
//! first land column, over `SHORE` columns): a *flat stretch* is a run of
//! `FLAT_RUN` or more columns whose top heights differ by at most
//! `FLAT_SPREAD`; a *cliff* is a rise of `CLIFF_DROP` or more within
//! `CLIFF_SPAN` columns.

use crate::validation::is_land;
use crate::{
    build_route, build_route_layout, find_route, validate_route, CoastEval, Corridor, DensityTerm,
    Layout, RegionCoord, Route, RouteParams, Thresholds, WorldConfig, CHECK_ANCHORAGE_REACHABLE,
    CHECK_CHANNEL_CLEAR, CHECK_COAST_CLEAR, CHECK_COAST_PRESENT,
};
use terrain::{Block, HEIGHT};

const K: usize = 2;
const QUICK_SEEDS: u64 = 2;
const FULL_SEEDS: u64 = 100;
const STEP: f64 = 8.0;
const SHORE: usize = 24;
const FLAT_RUN: usize = 8;
const FLAT_SPREAD: i32 = 1;
const CLIFF_SPAN: usize = 3;
const CLIFF_DROP: i32 = 4;

fn coast_params(layout: &Layout) -> (f64, f64) {
    layout
        .density
        .iter()
        .find_map(|d| match d {
            DensityTerm::Coast {
                near, ramp, width, ..
            } => Some((near.0, near.1 + ramp.1 + width)),
            _ => None,
        })
        .expect("a Coast term")
}

fn top_y(blocks: &[u8]) -> i32 {
    blocks
        .iter()
        .rposition(|&b| b != Block::Air as u8 && b != Block::Water as u8)
        .map_or(0, |y| y as i32)
}

/// Top heights from the first land column along each right-hand normal.
fn shore_profiles(layout: &Layout, route: &Route) -> Vec<Vec<i32>> {
    let (near, far) = coast_params(layout);
    let (r0, r1) = (near.ceil() as i32, far.floor() as i32);
    let mut out = Vec::new();
    for seg in route.points.windows(2) {
        let ([ax, az], [bx, bz]) = (seg[0], seg[1]);
        let len = (bx - ax).hypot(bz - az);
        let (nx, nz) = (-(bz - az) / len, (bx - ax) / len);
        let at = |t: f64, r: i32| {
            let r = r as f64;
            (
                (ax + (bx - ax) * t + r * nx).round() as i32,
                (az + (bz - az) * t + r * nz).round() as i32,
            )
        };
        let n = (len / STEP).ceil() as usize;
        let cols: Vec<_> = (0..=n)
            .flat_map(|i| [r0, r1].map(|r| at(i as f64 / n as f64, r)))
            .collect();
        let x0 = cols.iter().map(|c| c.0).min().unwrap();
        let z0 = cols.iter().map(|c| c.1).min().unwrap();
        let w = (cols.iter().map(|c| c.0).max().unwrap() - x0 + 1) as u32;
        let d = (cols.iter().map(|c| c.1).max().unwrap() - z0 + 1) as u32;
        let region = layout.generate_region(x0, z0, w, d, false);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let cols: Vec<_> = (r0..=r1)
                .map(|r| {
                    let (x, z) = at(t, r);
                    let (lx, lz) = ((x - x0) as u32, (z - z0) as u32);
                    let s = region.index(lx, 0, lz);
                    (
                        is_land(&region, lx, lz),
                        top_y(&region.blocks[s..s + HEIGHT]),
                    )
                })
                .collect();
            if let Some(first) = cols.iter().position(|c| c.0) {
                out.push(cols[first..].iter().take(SHORE).map(|c| c.1).collect());
            }
        }
    }
    out
}

fn has_flat_stretch(p: &[i32]) -> bool {
    p.windows(FLAT_RUN)
        .any(|w| w.iter().max().unwrap() - w.iter().min().unwrap() <= FLAT_SPREAD)
}

fn has_cliff(p: &[i32]) -> bool {
    p.windows(CLIFF_SPAN + 1)
        .any(|w| w[CLIFF_SPAN] - w[0] >= CLIFF_DROP)
}

/// Attempts `find_route` would need with the coast terms removed and the two
/// coast checks ignored.
fn attempts_without_coast(start: u64, t: &Thresholds) -> u32 {
    let coast_checks = [CHECK_COAST_PRESENT, CHECK_COAST_CLEAR];
    for i in 0..t.max_attempts.max(1) {
        let seed = start + i as u64;
        let route = build_route(seed, K);
        let (mut layout, levels) = build_route_layout(&WorldConfig { seed }, &route);
        layout
            .density
            .retain(|d| !matches!(d, DensityTerm::Coast { .. }));
        let r = validate_route(&layout, &levels, &route, t);
        if r.checks
            .iter()
            .all(|c| c.passed || coast_checks.contains(&c.name))
        {
            return i + 1;
        }
    }
    t.max_attempts
}

fn median(v: &mut [u32]) -> f64 {
    v.sort_unstable();
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2] as f64
    } else {
        (v[n / 2 - 1] + v[n / 2]) as f64 / 2.0
    }
}

/// Every region with a nonzero coast weight is in the corridor.
fn assert_coast_in_corridor(layout: &Layout, route: &Route) {
    let corridor = Corridor::new(route, RouteParams::shipped().corridor_margin);
    let coasts: Vec<CoastEval> = layout.density.iter().filter_map(CoastEval::new).collect();
    let xs = route.points.iter().map(|p| p[0]);
    let zs = route.points.iter().map(|p| p[1]);
    let lo = |it: &mut dyn Iterator<Item = f64>| it.fold(f64::MAX, f64::min) as i32 - 400;
    let hi = |it: &mut dyn Iterator<Item = f64>| it.fold(f64::MIN, f64::max) as i32 + 400;
    let (x0, x1) = (lo(&mut xs.clone()), hi(&mut xs.clone()));
    let (z0, z1) = (lo(&mut zs.clone()), hi(&mut zs.clone()));
    for x in (x0..x1).step_by(4) {
        for z in (z0..z1).step_by(4) {
            if coasts.iter().any(|c| c.weight(x, z) > 0.0) {
                let rc = RegionCoord::containing(x, z);
                assert!(
                    corridor.contains(rc),
                    "coast at ({x}, {z}) outside corridor"
                );
            }
        }
    }
}

/// `(attempts before the coast, attempts after, flat stretch, cliff)` for one
/// start seed.
fn one_seed(start: u64, t: &Thresholds) -> (u32, u32, bool, bool) {
    let f = find_route(start, K, t).expect("a route within the cap");
    for name in [
        CHECK_COAST_PRESENT,
        CHECK_ANCHORAGE_REACHABLE,
        CHECK_COAST_CLEAR,
        CHECK_CHANNEL_CLEAR,
    ] {
        let found: Vec<_> = f.report.checks.iter().filter(|c| c.name == name).collect();
        assert!(
            !found.is_empty() && found.iter().all(|c| c.passed),
            "{name}"
        );
    }
    assert_coast_in_corridor(&f.layout, &f.route);
    let profiles = shore_profiles(&f.layout, &f.route);
    (
        attempts_without_coast(start, t),
        f.attempts,
        profiles.iter().any(|p| has_flat_stretch(p)),
        profiles.iter().any(|p| has_cliff(p)),
    )
}

fn run(seeds: u64) -> Vec<(u32, u32, bool, bool)> {
    let t = Thresholds::shipped();
    let next = std::sync::atomic::AtomicU64::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= seeds {
                    break;
                }
                let r = one_seed(i * 1000, &t);
                out.lock().unwrap().push((i, r));
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|e| e.0);
    v.into_iter().map(|e| e.1).collect()
}

fn report(seeds: u64) -> (bool, bool) {
    let rows = run(seeds);
    let mut before: Vec<u32> = rows.iter().map(|r| r.0).collect();
    let mut after: Vec<u32> = rows.iter().map(|r| r.1).collect();
    let (flat, cliff) = (rows.iter().any(|r| r.2), rows.iter().any(|r| r.3));
    let retried = |v: &[u32]| v.iter().filter(|&&a| a > 1).count();
    println!(
        "{seeds} seeds: retried before coast {}, after {}; median attempts before {}, after {}",
        retried(&before),
        retried(&after),
        median(&mut before),
        median(&mut after)
    );
    (flat, cliff)
}

#[test]
fn coast_acceptance_quick() {
    report(QUICK_SEEDS);
}

#[test]
#[ignore = "slow: cargo test -p layout --release route_coast_tests -- --ignored --nocapture"]
fn coast_acceptance_100_seeds() {
    let (flat, cliff) = report(FULL_SEEDS);
    assert!(flat, "no flat stretch of {FLAT_RUN} shore columns");
    assert!(
        cliff,
        "no cliff of {CLIFF_DROP} within {CLIFF_SPAN} columns"
    );
}

#[test]
fn coast_blocks_do_not_depend_on_region_origin_or_size() {
    let seed = 11;
    let route = build_route(seed, K);
    let (layout, _) = build_route_layout(&WorldConfig { seed }, &route);
    let corridor = Corridor::new(&route, 0).regions();
    let (pad_x, pad_z) = (5, 3);
    for c in corridor {
        let own = layout.generate_layout_region_at(c, false).region;
        let (x0, z0) = c.origin();
        let (w, d) = (own.width + 9, own.depth + 7);
        let big = layout
            .generate_layout_region(x0 - pad_x, z0 - pad_z, w, d, false)
            .region;
        for z in 0..own.depth {
            for x in 0..own.width {
                let a = own.index(x, 0, z);
                let b = big.index(x + pad_x as u32, 0, z + pad_z as u32);
                assert!(
                    own.blocks[a..a + HEIGHT] == big.blocks[b..b + HEIGHT],
                    "region {c:?} column ({x}, {z})"
                );
            }
        }
    }
}
