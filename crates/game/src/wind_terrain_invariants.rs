//! Invariants of the terrain-shaped wind over the real `Wind::at` on a fixed
//! seed: determinism, continuity, player blocks not counted and world output
//! unchanged. See docs/design/terrain-wind-shelter.md Phase A (Things to
//! check). Step bounds are built from the `data/wind.toml` keys and the
//! slopes of the noise primitive, never a bare tolerance.

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::f64::consts::SQRT_2;

    use crate::clock::TICK_SECONDS;
    use crate::collision::CollisionWorld;
    use crate::farm::FarmWorld;
    use crate::walk::RegionSet;
    use crate::wind::WindNoise;
    use crate::wind_config::WindConfig;
    use crate::wind_field::Wind;
    use crate::wind_height_cache::WindHeightCache;
    use crate::wind_roughness_config::RoughnessConfig;
    use crate::wind_terrain::terrain_wind;
    use terrain::{Block, HEIGHT, SEA_LEVEL};

    const SEED: u64 = 12345;
    const TIMES: [f64; 3] = [0.0, 4000.0, 30000.0];

    fn cfg() -> WindConfig {
        WindConfig::default_from_data().unwrap()
    }

    fn rc() -> RoughnessConfig {
        RoughnessConfig::default_from_data().unwrap()
    }

    fn wind() -> Wind {
        Wind::new(SEED, cfg(), &rc())
    }

    fn norm(a: (f64, f64), b: (f64, f64)) -> f64 {
        ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt()
    }

    /// Spread-out columns, plus columns on height and roughness cell edges.
    fn columns() -> Vec<(f64, f64)> {
        let mut v = Vec::new();
        for i in 0..8 {
            for j in 0..8 {
                v.push((i as f64 * 389.0 - 1500.0, j as f64 * 307.0 - 1200.0));
            }
        }
        let (hc, rcell) = (cfg().height.cell as f64, rc().params().cell_size as f64);
        for k in -3..3 {
            v.push((k as f64 * hc, 17.0 + k as f64 * 5.0));
            v.push((-29.0 + k as f64 * 3.0, k as f64 * hc));
            v.push((k as f64 * rcell, k as f64 * rcell));
        }
        v
    }

    /// Query points `(x, y, z, ticks)`: at the ground, just above it and high up.
    fn points(w: &Wind) -> Vec<(f64, f64, f64, f64)> {
        let off = cfg().surface_offset;
        let mut v = Vec::new();
        for (i, (x, z)) in columns().into_iter().enumerate() {
            let ground = w.surface_height(x, z) - off;
            let y = ground + [0.0, 0.5, 3.0, 20.0][i % 4];
            v.push((x, y, z, TIMES[i % 3]));
        }
        v
    }

    #[test]
    fn overlapping_cold_evicting_and_replayed_queries_agree_bitwise() {
        let warm = wind();
        let pts = points(&warm);
        let first: Vec<_> = pts
            .iter()
            .map(|&(x, y, z, t)| warm.at(x, y, z, t))
            .collect();
        // Overlapping windows: a second instance walks the points from the
        // middle out, so its cache was filled around other origins.
        let other = wind();
        let n = pts.len();
        for k in 0..n {
            let i = (n / 2 + k) % n;
            let (x, y, z, t) = pts[i];
            assert_eq!(other.at(x, y, z, t), first[i], "overlap at {i}");
        }
        // Cold: a fresh instance per query.
        for (i, &(x, y, z, t)) in pts.iter().enumerate().step_by(5) {
            assert_eq!(wind().at(x, y, z, t), first[i], "cold at {i}");
        }
        // Evicting: one cell held, so nearly every lookup refills.
        let tiny = Wind::with_height_cells(SEED, cfg(), &rc(), 1);
        for (i, &(x, y, z, t)) in pts.iter().enumerate().rev() {
            assert_eq!(tiny.at(x, y, z, t), first[i], "evicting at {i}");
        }
        // Replay: the same sequence on a new instance reproduces the record.
        let replay = wind();
        let again: Vec<_> = pts
            .iter()
            .map(|&(x, y, z, t)| replay.at(x, y, z, t))
            .collect();
        assert_eq!(again, first);
        // The warm instance answers the same after all of that.
        for (i, &(x, y, z, t)) in pts.iter().enumerate() {
            assert_eq!(warm.at(x, y, z, t), first[i]);
        }
    }

    /// Slopes of the noise primitive: `(k0, k1, k2)` are the largest value,
    /// first difference and second difference per sample unit, measured on a
    /// dense patch with a 25% margin.
    fn noise_slopes(n: &WindNoise) -> (f64, f64, f64) {
        let (h, mut k) = (1e-2, (0.0f64, 0.0f64, 0.0f64));
        for i in 0..400 {
            for j in 0..400 {
                let (x, z) = (i as f64 * 0.037 - 7.0, j as f64 * 0.041 - 8.0);
                for f in [
                    |n: &WindNoise, x, z| n.pressure(x, z),
                    |n: &WindNoise, x, z| n.gust(x, z),
                ] {
                    let (a, bx, bz) = (f(n, x, z), f(n, x + h, z), f(n, x, z + h));
                    let (cx, cz) = (f(n, x - h, z), f(n, x, z - h));
                    k.0 = k.0.max(a.abs());
                    k.1 = k.1.max(((bx - a) / h).abs()).max(((bz - a) / h).abs());
                    k.2 =
                        k.2.max(((bx - 2.0 * a + cx) / (h * h)).abs())
                            .max(((bz - 2.0 * a + cz) / (h * h)).abs());
                }
            }
        }
        (1.25 * k.0, 1.25 * k.1, 1.25 * k.2)
    }

    /// Per-unit step bounds of `Wind::at` at `ticks`: `(position, height, time)`
    /// in blocks per second per block, per block and per tick. Each layer's
    /// slope is a product of the data keys; the sum is doubled for the cross
    /// terms dropped.
    fn step_bounds(
        c: &WindConfig,
        r: &RoughnessConfig,
        k: (f64, f64, f64),
        ticks: f64,
    ) -> [f64; 3] {
        // |grad H| and |grad H_wide|: generated ground spans SEA_LEVEL..HEIGHT
        // and the lattice nodes are `height.step` apart.
        let gmax = (HEIGHT as f64 - SEA_LEVEL as f64) / c.height.step as f64;
        let f = c.speed_scale * SQRT_2 * k.1; // largest front speed
        let df = c.speed_scale * SQRT_2 * k.2 / c.front_size; // per block
        let e = c.exposure.ceiling;
        let wob = (c.gust_strength + c.direction_wobble) * k.0;
        let a = 1.0 + wob;
        let ch = &c.channel;
        let turn =
            ch.strength * (3.0 * gmax / ch.depth_ramp + 4.5 * gmax / (ch.grad_ramp * ch.delta));
        let aim = 1.0 + c.shelter.rise_gain() * gmax;
        let exp_y = c.exposure.step_bound(1.0);
        let sh_y = c.shelter.height_gain();
        let terrain_x = (df + f * turn) * e * aim + f * (exp_y * gmax + e * sh_y * gmax);
        let gust_x = f * e * wob / k.0 * k.1 / c.gust_size * (1.0 + ticks * TICK_SECONDS * df);
        let rough_x = f * e * a * r.roughness_drag / r.params().step as f64;
        let x = 2.0 * (a * terrain_x + gust_x + rough_x);
        let y = 2.0 * f * (a * (exp_y + e * sh_y) + e * wob * sh_y);
        let drift = (c.front_drift[0].powi(2) + c.front_drift[1].powi(2)).sqrt();
        let gust_t =
            f * e * wob / k.0 * k.1 / c.gust_size * (f + ticks * TICK_SECONDS * df * drift);
        let t = 2.0 * TICK_SECONDS * (a * e * aim * df * drift + gust_t);
        [x, y, t]
    }

    #[test]
    fn small_steps_give_small_steps_across_cells_and_the_ground() {
        let (c, w) = (cfg(), wind());
        let k = noise_slopes(&WindNoise::new(SEED));
        // The bounds hold for the steepest ground the generator can make, so
        // the step is small enough that they still rule out a visible jump.
        let e = 1e-8;
        let off = c.surface_offset;
        for (x, y, z, t) in points(&w) {
            let [bx, by, bt] = step_bounds(&c, &rc(), k, t);
            let a = w.at(x, y, z, t);
            // Straddle the point, so cell edges and the ground fall inside a step.
            let around = |dx: f64, dy: f64, dz: f64, dt: f64| {
                let lo = w.at(x - dx / 2.0, y - dy / 2.0, z - dz / 2.0, t - dt / 2.0);
                let hi = w.at(x + dx / 2.0, y + dy / 2.0, z + dz / 2.0, t + dt / 2.0);
                norm(lo, hi)
            };
            assert!(around(e, 0.0, 0.0, 0.0) <= bx * e, "x at {x} {z} {t}");
            assert!(around(0.0, 0.0, e, 0.0) <= bx * e, "z at {x} {z} {t}");
            assert!(around(0.0, e, 0.0, 0.0) <= by * e, "y at {x} {y} {z}");
            assert!(around(0.0, 0.0, 0.0, e) <= bt * e, "t at {x} {z} {t}");
            // Through the ground itself.
            let ground = w.surface_height(x, z) - off;
            let lo = w.at(x, ground - e / 2.0, z, t);
            let hi = w.at(x, ground + e / 2.0, z, t);
            assert!(norm(lo, hi) <= by * e, "ground at {x} {z}");
            assert!(a.0.is_finite() && a.1.is_finite());
            // No jump: a jump straddled by the step does not shrink with it, a
            // smooth field moves about a quarter as far over a quarter step.
            let s = 1e-4;
            let axes = [
                (s, 0.0, 0.0, 0.0),
                (0.0, s, 0.0, 0.0),
                (0.0, 0.0, s, 0.0),
                (0.0, 0.0, 0.0, s),
            ];
            for (dx, dy, dz, dt) in axes {
                let (big, small) = (
                    around(dx, dy, dz, dt),
                    around(dx / 4.0, dy / 4.0, dz / 4.0, dt / 4.0),
                );
                assert!(small <= 0.5 * big + 1e-12, "jump at {x} {y} {z} {t}");
            }
        }
    }

    /// `terrain_wind` over the real height cache: rotating the incoming wind
    /// moves the result by at most `exposure_ceiling * (1 + rise_gain * gmax)`
    /// times the change in the incoming vector, at any speed down to calm.
    #[test]
    fn turning_the_wind_gives_small_steps_down_to_calm() {
        let c = cfg();
        let cache = RefCell::new(WindHeightCache::new(SEED, &c, 64));
        let gmax = (HEIGHT as f64 - SEA_LEVEL as f64) / c.height.step as f64;
        let lip = c.exposure.ceiling * (1.0 + c.shelter.rise_gain() * gmax);
        let w = wind();
        for (x, z) in columns().into_iter().step_by(3) {
            let y = w.surface_height(x, z);
            for speed in [0.0, 1e-4, 0.5 * c.shelter.epsilon, 3.0, 11.0] {
                let at = |s: f64| {
                    // Rational rotation, no trig: s runs once around the circle.
                    let (p, q) = (1.0 - s * s, 2.0 * s);
                    let n = 1.0 + s * s;
                    let inc = (speed * p / n, speed * q / n);
                    (
                        inc,
                        terrain_wind(&mut cache.borrow_mut(), &c, inc, x, y, z).wind,
                    )
                };
                let mut prev = at(-4.0);
                for i in 1..=800 {
                    let next = at(-4.0 + i as f64 * 0.01);
                    let moved = norm(prev.0, next.0);
                    assert!(
                        norm(prev.1, next.1) <= lip * moved + 1e-12,
                        "{x} {z} {speed}"
                    );
                    prev = next;
                }
                if speed == 0.0 {
                    assert_eq!(prev.1, (0.0, 0.0));
                }
            }
        }
    }

    /// Zero front wind: the real wind is zero everywhere, and stays zero (no
    /// jump) while the direction the shelter would look turns.
    #[test]
    fn calm_front_wind_is_zero_whatever_the_direction() {
        let mut c = cfg();
        c.speed_scale = 0.0;
        let calm = Wind::new(SEED, c, &rc());
        for (x, y, z, t) in points(&calm) {
            for dt in [0.0, 1.0, 1000.0] {
                assert_eq!(calm.at(x, y, z, t + dt), (0.0, 0.0));
            }
        }
    }

    #[test]
    fn placing_and_removing_blocks_changes_no_wind() {
        let w = wind();
        let pts = points(&w);
        let before: Vec<_> = pts.iter().map(|&(x, y, z, t)| w.at(x, y, z, t)).collect();
        let mut world = FarmWorld::new(RegionSet::default());
        world
            .base_mut()
            .push(terrain::generate_region(SEED, -64, -64, 128, 128));
        // A tall wall upwind and a roof right over each point near the origin,
        // then the same blocks dug out again.
        let near: Vec<_> = pts
            .iter()
            .filter(|p| p.0.abs() < 64.0 && p.2.abs() < 64.0)
            .collect();
        for edit in [Block::Stone, Block::Air] {
            for &&(x, y, z, _) in &near {
                let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
                for d in -8..8 {
                    for h in 0..40 {
                        world.set_block(bx - 12, by + h - 4, bz + d, edit);
                    }
                    world.set_block(bx + d, by + 2, bz, edit);
                }
                assert_eq!(world.block_at(bx - 12, by, bz), edit);
            }
            let after: Vec<_> = pts.iter().map(|&(x, y, z, t)| w.at(x, y, z, t)).collect();
            assert_eq!(after, before);
            let fresh = wind();
            for (i, &(x, y, z, t)) in pts.iter().enumerate() {
                assert_eq!(fresh.at(x, y, z, t), before[i]);
            }
        }
        assert!(!near.is_empty());
    }

    #[test]
    fn climate_and_coarse_heightmap_unchanged_by_wind() {
        let survey = || {
            let coarse = terrain::generate_coarse_heightmap(SEED, -512, -512, 8, 128, 128);
            let cl = terrain::generate_climate(SEED, -300, -200, 96, 64, &[], &[]);
            (coarse, cl.temperature, cl.humidity, cl.biome)
        };
        let before = survey();
        let w = wind();
        for (x, y, z, t) in points(&w) {
            w.at(x, y, z, t);
            w.roughness_at(x, z);
        }
        let after = survey();
        assert_eq!(after, before);
        // An independent generation of the same seed agrees with both.
        assert_eq!(survey(), before);
        assert!(before.0.chunks(4).any(|s| s[0] as i32 >= SEA_LEVEL));
    }
}
