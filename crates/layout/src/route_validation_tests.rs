use crate::validation::*;
use crate::{
    build_route, build_route_layout, validate_route, DensityTerm, Layout, Level, Route, Thresholds,
    WorldConfig, CHECK_ANCHORAGE_REACHABLE, CHECK_CHANNEL_CLEAR, CHECK_COAST_CLEAR,
    CHECK_COAST_PRESENT,
};

fn level(id: &str, anchorage: [i32; 2]) -> Level {
    Level {
        id: id.into(),
        week: 1,
        anchorage,
        island_center: [anchorage[0], anchorage[1] + 400],
        spawn_water_radius: 8.0,
        supplies: Vec::new(),
    }
}

fn levels() -> Vec<Level> {
    vec![level("one", [0, 0]), level("two", [100, 0])]
}

fn route() -> Route {
    Route {
        points: vec![[0.0, 0.0], [100.0, 0.0]],
    }
}

fn radial(center: (f64, f64), r_inner: f64, delta: f64) -> DensityTerm {
    DensityTerm::RadialBaseHeight {
        center,
        r_inner,
        r_outer: r_inner + 10.0,
        delta,
    }
}

fn channel(z: f64) -> DensityTerm {
    DensityTerm::Channel {
        points: vec![(-20.0, z), (120.0, z)],
        half_width: 6.0,
        falloff: 6.0,
        depth_below_sea: 4.0,
        clear_above: 4,
    }
}

/// Open sea around the route, with a mountain across the middle of it when
/// `wall` is set.
fn layout(wall: bool, channel_z: Option<f64>) -> Layout {
    let mut density = vec![radial((50.0, 0.0), 300.0, -60.0)];
    if wall {
        // A ridge along x = 50, long enough to span the whole window.
        density.extend((-20..=20).map(|i| radial((50.0, i as f64 * 10.0), 12.0, 90.0)));
    }
    density.extend(channel_z.map(channel));
    Layout {
        seed: 3,
        density,
        ..Layout::default()
    }
}

fn check<'a>(r: &'a ValidationReport, name: &str) -> &'a CheckResult {
    r.check(name).unwrap_or_else(|| panic!("no {name}: {r:?}"))
}

#[test]
fn open_sea_with_clear_channel_passes() {
    let l = layout(false, Some(0.0));
    let r = validate_route(&l, &levels(), &route(), &Thresholds::shipped());
    assert!(check(&r, CHECK_ANCHORAGE_REACHABLE).passed, "{r:?}");
    assert!(check(&r, CHECK_CHANNEL_CLEAR).passed, "{r:?}");
}

#[test]
fn blocked_segment_fails_and_names_the_pair() {
    let l = layout(true, None);
    let r = validate_route(&l, &levels(), &route(), &Thresholds::shipped());
    let c = check(&r, CHECK_ANCHORAGE_REACHABLE);
    assert!(!c.passed);
    assert!(c.required.contains("one") && c.required.contains("two"));
}

#[test]
fn one_check_per_pair_and_level_checks_included() {
    let mut lv = levels();
    lv.push(level("three", [200, 0]));
    let route = Route {
        points: vec![[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]],
    };
    let r = validate_route(
        &layout(false, Some(0.0)),
        &lv,
        &route,
        &Thresholds::shipped(),
    );
    let n = |name: &str| r.checks.iter().filter(|c| c.name == name).count();
    assert_eq!(n(CHECK_ANCHORAGE_REACHABLE), 2);
    assert_eq!(n(CHECK_ISLAND_AREA), 3);
    assert_eq!(n(CHECK_CHANNEL_CLEAR), 1);
}

#[test]
fn solid_block_in_clearance_band_fails_channel_clear() {
    // The channel is carved 60 blocks off the route, so the wall stands in
    // the route's channel cells.
    let l = layout(true, Some(60.0));
    let r = validate_route(&l, &levels(), &route(), &Thresholds::shipped());
    let c = check(&r, CHECK_CHANNEL_CLEAR);
    assert!(!c.passed && c.measured > 0.0, "{c}");
}

#[test]
fn route_point_far_from_anchorage_is_still_checked() {
    // The second route point is 200 blocks from its anchorage; the wall
    // across the segment at z = 150 lies outside the margin-grown box of the
    // two anchorages (z in -56..=56).
    let route = Route {
        points: vec![[0.0, 0.0], [100.0, 200.0]],
    };
    let mut l = layout(false, Some(0.0));
    l.density
        .extend((-2..=14).map(|i| radial((i as f64 * 10.0, 150.0), 12.0, 90.0)));
    let r = validate_route(&l, &levels(), &route, &Thresholds::shipped());
    let c = check(&r, CHECK_CHANNEL_CLEAR);
    assert!(!c.passed && c.measured > 0.0, "{c}");
}

#[test]
fn route_without_channel_term_fails_channel_clear() {
    let l = layout(false, None);
    let r = validate_route(&l, &levels(), &route(), &Thresholds::shipped());
    assert!(!check(&r, CHECK_CHANNEL_CLEAR).passed);
}

fn named<'a>(r: &'a ValidationReport, name: &str) -> Vec<&'a CheckResult> {
    r.checks.iter().filter(|c| c.name == name).collect()
}

#[test]
fn treeless_island_fails_the_tree_check_naming_the_level() {
    // Sea over the islands' windows too: no island at all, so no trees.
    let mut l = layout(false, Some(0.0));
    l.density.push(radial((50.0, 400.0), 300.0, -60.0));
    let r = validate_route(&l, &levels(), &route(), &Thresholds::shipped());
    let trees = named(&r, CHECK_TREES);
    assert_eq!(trees.len(), 2, "{r:?}");
    assert!(trees.iter().all(|c| !c.passed));
    assert!(trees[0].required.starts_with("one:") && trees[1].required.starts_with("two:"));
}

#[test]
fn both_decorated_checks_are_reported_per_level() {
    let r = validate_route(
        &layout(false, Some(0.0)),
        &levels(),
        &route(),
        &Thresholds::shipped(),
    );
    assert_eq!(named(&r, CHECK_TREES).len(), 2);
    assert_eq!(named(&r, CHECK_CLEAR_FLAT).len(), 2);
}

#[test]
fn decorated_results_do_not_depend_on_window_origin() {
    // Shifting the whole world (layout density, levels, route) is not the
    // same world, so compare overlapping windows of one layout instead.
    let l = layout(false, Some(0.0));
    let t = Thresholds::shipped();
    let (x0, z0, w, d) = crate::window(&levels()[0], &t);
    let big = l.generate_region(x0 - 17, z0 - 9, w + 40, d + 25, true);
    let small = l.generate_region(x0, z0, w, d, true);
    for z in 0..d {
        for x in 0..w {
            let (bi, si) = (big.index(x + 17, 0, z + 9), small.index(x, 0, z));
            assert_eq!(
                big.blocks[bi..bi + terrain::HEIGHT],
                small.blocks[si..si + terrain::HEIGHT]
            );
        }
    }
    let a = validate_route(&l, &levels(), &route(), &t);
    let b = validate_route(&l, &levels(), &route(), &t);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

fn route_with_coast(seed: u64) -> (Route, Layout, Vec<Level>) {
    let route = build_route(seed, 2);
    let (layout, levels) = build_route_layout(&WorldConfig { seed }, &route);
    (route, layout, levels)
}

#[test]
fn built_route_passes_both_coast_checks() {
    let (route, l, lv) = route_with_coast(11);
    let r = validate_route(&l, &lv, &route, &Thresholds::shipped());
    assert!(check(&r, CHECK_COAST_PRESENT).passed, "{r:?}");
    assert!(check(&r, CHECK_COAST_CLEAR).passed, "{r:?}");
}

#[test]
fn route_without_coast_term_fails_both_coast_checks() {
    let (route, mut l, lv) = route_with_coast(11);
    l.density
        .retain(|d| !matches!(d, DensityTerm::Coast { .. }));
    let r = validate_route(&l, &lv, &route, &Thresholds::shipped());
    assert!(!check(&r, CHECK_COAST_PRESENT).passed, "{r:?}");
    assert!(!check(&r, CHECK_COAST_CLEAR).passed, "{r:?}");
}

#[test]
fn coast_inside_the_channel_fails_coast_clear() {
    // The coast line runs 20 blocks north of the route, so with `near` 10
    // its land starts rising at z = -10, across the channel's 6 block
    // half-width.
    let mut l = layout(false, Some(0.0));
    l.density.push(DensityTerm::Coast {
        points: vec![(-20.0, -20.0), (120.0, -20.0)],
        seed: 3,
        near: (10.0, 10.0),
        ramp: (8.0, 8.0),
        height: (6.0, 6.0),
        width: 20.0,
        fade: 10.0,
        wobble_length: 200.0,
    });
    let r = validate_route(&l, &levels(), &route(), &Thresholds::shipped());
    let c = check(&r, CHECK_COAST_CLEAR);
    assert!(!c.passed && c.measured > 0.0, "{c}");
}

#[test]
fn one_coast_check_of_each_kind() {
    let (route, l, lv) = route_with_coast(11);
    let r = validate_route(&l, &lv, &route, &Thresholds::shipped());
    assert_eq!(named(&r, CHECK_COAST_PRESENT).len(), 1);
    assert_eq!(named(&r, CHECK_COAST_CLEAR).len(), 1);
}
