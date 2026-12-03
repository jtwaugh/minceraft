//! Terrain-shaped wind on real seeds: hilltop, ridge, valley and a raft under
//! a cliff. See docs/design/terrain-wind-shelter.md Phase A (Things to check:
//! behaviour tests on a fixed seed).
//!
//! Features are found by scanning the height cache and the coarse heightmap,
//! never by coordinates, and each seed in `SEEDS` is tried in turn. Every
//! comparison runs the real `Wind::at` at one time with fronts so large that
//! the front wind is the same at both points (checked), and gusts, roughness
//! drag and the speed clamp turned off so only the terrain differs.

use crate::wind::WindNoise;
use crate::wind_config::WindConfig;
use crate::wind_field::Wind;
use crate::wind_front::front_wind;
use crate::wind_height_cache::WindHeightCache;
use crate::wind_roughness_config::RoughnessConfig;
use terrain::SEA_LEVEL;

const SEEDS: [u64; 4] = [12345, 1, 42, 9001];
/// Scan window: `SIDE` samples a side at `STEP` blocks, from `-ORIGIN`.
const STEP: i32 = 8;
const SIDE: usize = 192;
const ORIGIN: i32 = 768;
/// Samples kept clear of the scan edge by every finder.
const MARGIN: isize = 8;
/// Least front speed a comparison is run at, blocks per second.
const MIN_FRONT: f64 = 2.0;
const SEA: f64 = SEA_LEVEL as f64;

type P = (isize, isize);

/// Shipped terrain keys. Fronts are so large the wind is uniform over the
/// scan and drift so fast that the tick picks its direction.
fn steady() -> WindConfig {
    let mut c = WindConfig::default_from_data().unwrap();
    c.front_size = 1.0e6;
    c.front_drift = [2.0e5, 7.0e4];
    c.gust_strength = 0.0;
    c.direction_wobble = 0.0;
    c.speed_floor = 0.0;
    c.speed_ceiling = 1.0e9;
    c
}

struct World {
    wind: Wind,
    noise: WindNoise,
    cfg: WindConfig,
    h: Vec<f64>,
    wide: Vec<f64>,
    water: Vec<bool>,
}

impl World {
    fn new(seed: u64) -> World {
        let cfg = steady();
        let rough = RoughnessConfig {
            roughness_drag: 0.0,
            ..RoughnessConfig::default_from_data().unwrap()
        };
        let raw = terrain::generate_coarse_heightmap(
            seed,
            -ORIGIN,
            -ORIGIN,
            STEP as u32,
            SIDE as u32,
            SIDE as u32,
        );
        let mut cache = WindHeightCache::new(seed, &cfg, 64);
        let (mut h, mut wide) = (Vec::new(), Vec::new());
        for k in 0..SIDE {
            for i in 0..SIDE {
                let (x, z) = xz((i as isize, k as isize));
                let (a, b) = cache.lookup(x, z);
                h.push(a);
                wide.push(b);
            }
        }
        World {
            wind: Wind::new(seed, cfg.clone(), &rough),
            noise: WindNoise::new(seed),
            water: raw.chunks(4).map(|s| i32::from(s[0]) < SEA_LEVEL).collect(),
            cfg,
            h,
            wide,
        }
    }

    fn h(&self, p: P) -> f64 {
        self.h[p.1 as usize * SIDE + p.0 as usize]
    }

    fn wide(&self, p: P) -> f64 {
        self.wide[p.1 as usize * SIDE + p.0 as usize]
    }

    fn water(&self, p: P) -> bool {
        self.water[p.1 as usize * SIDE + p.0 as usize]
    }

    fn inner(&self) -> impl Iterator<Item = P> {
        let r = MARGIN..SIDE as isize - MARGIN;
        r.clone().flat_map(move |k| r.clone().map(move |i| (i, k)))
    }

    fn front(&self, x: f64, z: f64, t: f64) -> (f64, f64) {
        front_wind(&self.noise, &self.cfg, x, z, t)
    }

    /// First tick whose front wind at the origin satisfies `want`.
    fn tick(&self, want: impl Fn(f64, f64) -> bool) -> Option<f64> {
        (0..4000)
            .map(f64::from)
            .find(|&t| want(self.front(0.0, 0.0, t).0, self.front(0.0, 0.0, t).1))
    }

    fn unit(&self, t: f64) -> (f64, f64) {
        let f = self.front(0.0, 0.0, t);
        (f.0 / norm(f), f.1 / norm(f))
    }

    fn surface(&self, p: P) -> (f64, f64, f64) {
        let (x, z) = xz(p);
        (x, self.wind.surface_height(x, z), z)
    }

    /// `Wind::at` at `a` and `b` at tick `t`, after checking the front wind
    /// is the same at both.
    fn pair(&self, a: (f64, f64, f64), b: (f64, f64, f64), t: f64) -> [(f64, f64); 2] {
        let (fa, fb) = (self.front(a.0, a.2, t), self.front(b.0, b.2, t));
        assert!(norm(fa) >= MIN_FRONT, "front {fa:?}");
        assert!(
            norm((fa.0 - fb.0, fa.1 - fb.1)) <= 1e-3 * norm(fa),
            "{fa:?} {fb:?}"
        );
        [a, b].map(|(x, y, z)| self.wind.at(x, y, z, t))
    }
}

fn xz(p: P) -> (f64, f64) {
    let w = |i: isize| (i as i32 * STEP - ORIGIN) as f64;
    (w(p.0), w(p.1))
}

/// `p` moved `n` samples along `u`, rounded to the scan lattice.
fn off(p: P, u: (f64, f64), n: f64) -> P {
    (
        p.0 + (u.0 * n).round() as isize,
        p.1 + (u.1 * n).round() as isize,
    )
}

fn norm(a: (f64, f64)) -> f64 {
    (a.0 * a.0 + a.1 * a.1).sqrt()
}

fn dist2(a: P, b: P) -> isize {
    (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2)
}

fn strong(x: f64, z: f64) -> bool {
    norm((x, z)) >= MIN_FRONT
}

/// The first seed in `SEEDS` on which `find` succeeds.
fn on_some_seed<T>(what: &str, find: impl Fn(&World) -> Option<T>) -> (World, T) {
    for seed in SEEDS {
        let w = World::new(seed);
        if let Some(found) = find(&w) {
            return (w, found);
        }
    }
    panic!("no {what} found on seeds {SEEDS:?}; widen the scan or add a seed");
}

#[test]
fn a_hilltop_is_windier_than_the_plain_around_it() {
    let (w, (t, hill, plain)) = on_some_seed("hilltop with a plain nearby", |w| {
        let t = w.tick(strong)?;
        let rise = |p: P| w.h(p) - w.wide(p);
        let hill = w
            .inner()
            .filter(|&p| !w.water(p) && rise(p) >= 8.0)
            .max_by(|&a, &b| rise(a).total_cmp(&rise(b)))?;
        let flat = |p: P| {
            (-4..=4).all(|dk| (-4..=4).all(|di| (w.h((p.0 + di, p.1 + dk)) - w.h(p)).abs() <= 1.0))
        };
        let plain = w
            .inner()
            .filter(|&p| dist2(p, hill) <= 32 * 32 && !w.water(p) && rise(p).abs() <= 1.0)
            .filter(|&p| flat(p))
            .min_by_key(|&p| dist2(p, hill))?;
        Some((t, hill, plain))
    });
    let [top, low] = w.pair(w.surface(hill), w.surface(plain), t);
    assert!(
        norm(top) > norm(low),
        "hill {hill:?} {top:?}, plain {plain:?} {low:?}"
    );
}

#[test]
fn downwind_of_a_ridge_is_calmer_than_upwind() {
    let (w, (t, up, down)) = on_some_seed("ridge across the wind", |w| {
        let t = w.tick(strong)?;
        let u = w.unit(t);
        w.inner().find_map(|p| {
            let (up, down) = (off(p, u, -2.0), off(p, u, 2.0));
            let ridge = [p, up, down].iter().all(|&q| !w.water(q))
                && w.h(p) - w.h(up) >= 8.0
                && w.h(p) - w.h(down) >= 8.0
                && (w.h(up) - w.h(down)).abs() <= 2.0
                // The windward face: nothing upwind of `up` rises above it.
                && (1..=4).all(|j| w.h(off(up, u, -f64::from(j))) <= w.h(up));
            ridge.then_some((t, up, down))
        })
    });
    let [windward, lee] = w.pair(w.surface(up), w.surface(down), t);
    assert!(
        norm(lee) < norm(windward),
        "up {up:?} {windward:?}, down {down:?} {lee:?}"
    );
}

#[test]
fn a_north_south_valley_turns_a_westerly() {
    let c = steady().channel;
    let (w, (t, floor)) = on_some_seed("north-south valley under a westerly", |w| {
        let t = w.tick(|x, z| x >= MIN_FRONT && z.abs() <= 0.2 * x)?;
        w.inner()
            .find(|&(i, k)| {
                let h = w.h((i, k));
                let gx = (w.h((i + 1, k)) - w.h((i - 1, k))) / (2 * STEP) as f64;
                let gz = (w.h((i, k + 1)) - w.h((i, k - 1))) / (2 * STEP) as f64;
                w.wide((i, k)) - h >= c.depth_ramp
                    && norm((gx, gz)) >= c.grad_ramp
                    && 2.0 * gz.abs() <= gx.abs()
                    // Walls east and west, open along the valley.
                    && (1..=6).any(|d| w.h((i - d, k)) >= h + 2.0)
                    && (1..=6).any(|d| w.h((i + d, k)) >= h + 2.0)
                    && [-2, 2].iter().all(|&d| (w.h((i, k + d)) - h).abs() <= 3.0)
            })
            .map(|p| (t, p))
    });
    let p = w.surface(floor);
    let [out, _] = w.pair(p, p, t);
    let f = w.front(p.0, p.2, t);
    // Share of the wind running east-west: smaller once turned along the valley.
    let (east_in, east_out) = (f.0.abs() / norm(f), out.0.abs() / norm(out));
    assert!(
        east_out < east_in - 0.01,
        "at {floor:?}: front {f:?} -> {out:?}"
    );
}

#[test]
fn a_raft_under_a_cliff_is_calmer_than_open_sea() {
    let (w, (t, coast, open)) = on_some_seed("cliff-backed coast and open sea", |w| {
        let t = w.tick(strong)?;
        let u = w.unit(t);
        let coast = w.inner().find(|&p| {
            (0..=2).all(|j| w.water(off(p, u, f64::from(j))))
                && (1..=4).any(|j| w.h(off(p, u, -f64::from(j))) >= SEA + 12.0)
        })?;
        let open = w
            .inner()
            .filter(|&p| w.water(p) && w.h(p) == SEA && w.wide(p) == SEA)
            .min_by_key(|&p| dist2(p, coast))?;
        Some((t, coast, open))
    });
    let raft = |p: P| (xz(p).0, SEA + 0.5, xz(p).1);
    let [under, out] = w.pair(raft(coast), raft(open), t);
    assert!(
        norm(under) < norm(out),
        "coast {coast:?} {under:?}, open {open:?} {out:?}"
    );
}
