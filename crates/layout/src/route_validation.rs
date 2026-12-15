//! Route validation (docs/design/world-layout.md 6.1 row "Anchorage reachable
//! from previous anchorage", Phase E).
//!
//! Choices made here:
//! - Level `i` is paired with `route.points[i]`; only
//!   `min(levels.len(), route.points.len())` of them are used.
//! - Each segment gets its own **decorated** window (navigability is measured
//!   on decorated terrain), without the layout's structures so the stamped
//!   raft does not block its own anchorage. The window is the box of the two
//!   anchorages and the segment's two route points, grown by
//!   `window_margin + raft_half_width` plus the channel's half-width.
//! - Each level also gets the decorated checks of `validate_decorated`
//!   (Phase G) on its `window(level, t)` generated with decoration on; their
//!   `required` text starts with the level id.
//! - With `toml-io`, each level also gets `sea_flora_clear`
//!   (`validate_sea_flora`) on its `window(level, t)` generated with the sea
//!   flora pass and the layout's structures.
//! - `anchorage_reachable` is one check per consecutive pair: A* over the
//!   eroded navigable set from one anchorage to the next. Its `name` is the
//!   shared constant; the pair is named in `required`.
//! - `channel_clear` takes `half_width` and `clear_above` from the first
//!   `DensityTerm::Channel` in the layout. A channel cell is a window column
//!   whose centre is within `half_width` of a route segment. It is blocked
//!   when any block from `SEA_LEVEL` up to (not including)
//!   `SEA_LEVEL + clear_above` is neither air nor water. With no `Channel`
//!   term in the layout the check fails.
//! - `coast_present` reads "continuous" (villages-and-villagers reconciliation
//!   note 16) as: every `COAST_STEP` blocks along each route segment, ends
//!   included, the right-hand normal has at least one land column (as in
//!   `is_land`) between `near.0` and `near.1 + ramp.1 + width` of the first
//!   `DensityTerm::Coast`, on undecorated terrain. `measured` is the number
//!   of samples without one. With no `Coast` term the check fails.
//! - `coast_clear` counts channel cells (as for `channel_clear`) where any
//!   `Coast` term has a nonzero weight. With no `Coast` term it fails.

use std::collections::BTreeSet;

use terrain::{Block, HEIGHT, SEA_LEVEL};

use crate::validation::{is_land, CheckResult, ValidationReport};
use crate::{
    erode, find_path, nearest_on_segment, validate_decorated, validate_level, window, CoastEval,
    DensityTerm, Layout, Level, NavMap, Route, Thresholds,
};

pub const CHECK_ANCHORAGE_REACHABLE: &str = "anchorage_reachable";
pub const CHECK_CHANNEL_CLEAR: &str = "channel_clear";
pub const CHECK_COAST_PRESENT: &str = "coast_present";
pub const CHECK_COAST_CLEAR: &str = "coast_clear";

/// Distance between coast samples along a route segment, in blocks.
const COAST_STEP: f64 = 16.0;

/// Route samples (every `COAST_STEP` along each segment, ends included)
/// with no land column on the right-hand normal between `near` and `far`.
fn coast_gaps(layout: &Layout, route: &Route, near: f64, far: f64) -> usize {
    let (r0, r1) = (near.ceil() as i32, far.floor() as i32);
    let mut gaps = 0;
    for seg in route.points.windows(2) {
        let ([ax, az], [bx, bz]) = (seg[0], seg[1]);
        let len = (bx - ax).hypot(bz - az);
        if len == 0.0 {
            continue;
        }
        let (nx, nz) = (-(bz - az) / len, (bx - ax) / len);
        let at = |[px, pz]: [f64; 2], r: i32| {
            let r = r as f64;
            ((px + r * nx).round() as i32, (pz + r * nz).round() as i32)
        };
        // Rounding is monotone, so the corners bound every sampled column.
        let corners = [
            at(seg[0], r0),
            at(seg[0], r1),
            at(seg[1], r0),
            at(seg[1], r1),
        ];
        let x0 = corners.iter().map(|c| c.0).min().unwrap();
        let z0 = corners.iter().map(|c| c.1).min().unwrap();
        let w = (corners.iter().map(|c| c.0).max().unwrap() - x0 + 1) as u32;
        let d = (corners.iter().map(|c| c.1).max().unwrap() - z0 + 1) as u32;
        let region = layout.generate_region(x0, z0, w, d, false);
        let n = (len / COAST_STEP).ceil() as usize;
        gaps += (0..=n)
            .filter(|&i| {
                let t = i as f64 / n as f64;
                let p = [ax + (bx - ax) * t, az + (bz - az) * t];
                !(r0..=r1).any(|r| {
                    let (x, z) = at(p, r);
                    is_land(&region, (x - x0) as u32, (z - z0) as u32)
                })
            })
            .count();
    }
    gaps
}

/// Window `(x0, z0, w, d)` for one anchorage pair: the box of the two
/// anchorages and the segment's two route points, grown by `margin`.
fn pair_window(
    from: &Level,
    to: &Level,
    pa: [f64; 2],
    pb: [f64; 2],
    margin: i32,
) -> (i32, i32, u32, u32) {
    let xs = [
        from.anchorage[0],
        to.anchorage[0],
        pa[0].floor() as i32,
        pb[0].floor() as i32,
    ];
    let zs = [
        from.anchorage[1],
        to.anchorage[1],
        pa[1].floor() as i32,
        pb[1].floor() as i32,
    ];
    let x0 = xs.into_iter().min().unwrap() - margin;
    let z0 = zs.into_iter().min().unwrap() - margin;
    (
        x0,
        z0,
        (xs.into_iter().max().unwrap() + margin - x0 + 1) as u32,
        (zs.into_iter().max().unwrap() + margin - z0 + 1) as u32,
    )
}

/// The A* path for each consecutive anchorage pair that has one, using the
/// same window and eroded navigable set as `validate_route`. Coordinates are
/// window-local.
pub fn anchorage_paths(
    layout: &Layout,
    levels: &[Level],
    route: &Route,
    t: &Thresholds,
) -> Vec<Vec<[i32; 2]>> {
    let bare = Layout {
        structures: Vec::new(),
        ..layout.clone()
    };
    let half_width = layout.density.iter().find_map(|d| match d {
        DensityTerm::Channel { half_width, .. } => Some(*half_width),
        _ => None,
    });
    let margin =
        t.window_margin + t.raft_half_width as i32 + half_width.unwrap_or(0.0).ceil() as i32;
    let pairs = levels.len().min(route.points.len()).saturating_sub(1);
    (0..pairs)
        .filter_map(|i| {
            let (from, to) = (&levels[i], &levels[i + 1]);
            let (x0, z0, w, d) =
                pair_window(from, to, route.points[i], route.points[i + 1], margin);
            let region = bare.generate_region(x0, z0, w, d, true);
            let nav = erode(&NavMap::from_region(&region, t), t.raft_half_width);
            let [a, b] = [from.anchorage, to.anchorage].map(|a| [a[0] - x0, a[1] - z0]);
            find_path(&nav, a, b)
        })
        .collect()
}

/// The Phase G checks for one level, on the decorated `window(level, t)`
/// without the layout's structures. `required` is prefixed with the level id.
fn decorated_checks(layout: &Layout, level: &Level, t: &Thresholds) -> Vec<CheckResult> {
    let (x0, z0, w, d) = window(level, t);
    let bare = Layout {
        structures: Vec::new(),
        ..layout.clone()
    };
    let region = bare.generate_region(x0, z0, w, d, true);
    let mut checks = validate_decorated(&region, level, t).checks;
    for c in &mut checks {
        c.required = format!("{}: {}", level.id, c.required);
    }
    checks
}

/// The sea flora check for one level, on its decorated `window(level, t)`
/// with sea flora. `required` is prefixed with the level id.
#[cfg(feature = "toml-io")]
fn sea_flora_checks(layout: &Layout, level: &Level, t: &Thresholds) -> Vec<CheckResult> {
    let (x0, z0, w, d) = window(level, t);
    let region = layout.generate_layout_region(x0, z0, w, d, true).region;
    let mut checks = crate::validate_sea_flora(&region, layout, level).checks;
    for c in &mut checks {
        c.required = format!("{}: {}", level.id, c.required);
    }
    checks
}

/// Validate every level, every consecutive anchorage pair and the channel
/// along `route`.
pub fn validate_route(
    layout: &Layout,
    levels: &[Level],
    route: &Route,
    t: &Thresholds,
) -> ValidationReport {
    let mut checks = Vec::new();
    for level in levels {
        checks.extend(validate_level(layout, level, t).checks);
        checks.extend(decorated_checks(layout, level, t));
        #[cfg(feature = "toml-io")]
        checks.extend(sea_flora_checks(layout, level, t));
    }
    let channel = layout.density.iter().find_map(|d| match d {
        DensityTerm::Channel {
            half_width,
            clear_above,
            ..
        } => Some((*half_width, *clear_above)),
        _ => None,
    });
    let (half_width, clear_above) = channel.unwrap_or((0.0, 0));
    let bare = Layout {
        structures: Vec::new(),
        ..layout.clone()
    };
    let margin = t.window_margin + t.raft_half_width as i32 + half_width.ceil() as i32;
    let coasts: Vec<CoastEval> = layout.density.iter().filter_map(CoastEval::new).collect();
    let mut blocked = BTreeSet::new();
    let mut coast_cols = BTreeSet::new();
    let pairs = levels.len().min(route.points.len()).saturating_sub(1);
    for i in 0..pairs {
        let (from, to) = (&levels[i], &levels[i + 1]);
        let [(ax, az), (bx, bz)] = [from.anchorage, to.anchorage].map(|a| (a[0], a[1]));
        let (pa, pb) = (route.points[i], route.points[i + 1]);
        let (x0, z0, w, d) = pair_window(from, to, pa, pb, margin);
        let region = bare.generate_region(x0, z0, w, d, true);
        let nav = erode(&NavMap::from_region(&region, t), t.raft_half_width);
        let path = find_path(&nav, [ax - x0, az - z0], [bx - x0, bz - z0]);
        checks.push(CheckResult {
            name: CHECK_ANCHORAGE_REACHABLE,
            measured: path.as_ref().map_or(0.0, |p| p.len() as f64),
            required: format!("path from {} to {}", from.id, to.id),
            passed: path.is_some(),
        });

        let (a, b) = ((pa[0], pa[1]), (pb[0], pb[1]));
        let lo = SEA_LEVEL as usize;
        let hi = (lo + clear_above.max(0) as usize).min(HEIGHT);
        for lz in 0..d {
            for lx in 0..w {
                let (x, z) = (x0 + lx as i32, z0 + lz as i32);
                if nearest_on_segment((x as f64, z as f64), a, b).0 > half_width * half_width {
                    continue;
                }
                if coasts.iter().any(|c| c.weight(x, z) > 0.0) {
                    coast_cols.insert((x, z));
                }
                let start = region.index(lx, 0, lz);
                let col = &region.blocks[start..start + HEIGHT];
                if col[lo..hi]
                    .iter()
                    .any(|&b| b != Block::Air as u8 && b != Block::Water as u8)
                {
                    blocked.insert((x, z));
                }
            }
        }
    }
    checks.push(CheckResult {
        name: CHECK_CHANNEL_CLEAR,
        measured: blocked.len() as f64,
        required: format!(
            "== 0 channel columns with solid blocks in SEA_LEVEL..SEA_LEVEL+{clear_above}, \
             and a Channel term in the layout"
        ),
        passed: channel.is_some() && blocked.is_empty(),
    });
    checks.push(CheckResult {
        name: CHECK_COAST_CLEAR,
        measured: coast_cols.len() as f64,
        required: "== 0 channel columns with a coast weight, and a Coast term in the layout".into(),
        passed: !coasts.is_empty() && coast_cols.is_empty(),
    });
    let coast = layout.density.iter().find_map(|d| match d {
        DensityTerm::Coast {
            near, ramp, width, ..
        } => Some((near.0, near.1 + ramp.1 + width)),
        _ => None,
    });
    let (near, far) = coast.unwrap_or((0.0, 0.0));
    let gaps = coast.map_or(0, |_| coast_gaps(&bare, route, near, far));
    checks.push(CheckResult {
        name: CHECK_COAST_PRESENT,
        measured: gaps as f64,
        required: format!(
            "== 0 samples every {COAST_STEP} blocks along the route with no land column \
             {near}..={far} blocks to the right, and a Coast term in the layout"
        ),
        passed: coast.is_some() && gaps == 0,
    });
    ValidationReport { checks }
}
