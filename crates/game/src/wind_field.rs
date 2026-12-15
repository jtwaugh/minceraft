//! The wind at a point: the front wind shaped by the terrain, with gusts and
//! direction wobble, its speed held between the floor and ceiling. See
//! docs/design/wind.md Phase A and docs/design/terrain-wind-shelter.md Phase A.

use std::cell::RefCell;

use crate::wind::WindNoise;
use crate::wind_config::WindConfig;
use crate::wind_drag::{self, DragParams};
use crate::wind_front::front_wind;
use crate::wind_grid::TerrainCell;
use crate::wind_gust::gust_at;
use crate::wind_height_cache::WindHeightCache;
use crate::wind_roughness_cache::RoughnessCache;
use crate::wind_roughness_config::RoughnessConfig;
use crate::wind_terrain::{terrain_wind_with, TerrainWind};

/// Roughness cells kept at once; eviction only costs a refill.
const ROUGHNESS_CELLS: usize = 64;
/// Height cells kept at once; eviction only costs a refill.
const HEIGHT_CELLS: usize = 64;
/// Height above ground the Phase A drag is evaluated at: full effect.
const GROUND: f64 = 0.0;

pub struct Wind {
    noise: WindNoise,
    cfg: WindConfig,
    drag: DragParams,
    /// A memo only; `at` stays `&self` and no value depends on its state.
    roughness: RefCell<RoughnessCache>,
    /// A memo only, like `roughness`.
    heights: RefCell<WindHeightCache>,
}

impl Wind {
    pub fn new(seed: u64, cfg: WindConfig, rough: &RoughnessConfig) -> Wind {
        Wind::with_height_cells(seed, cfg, rough, HEIGHT_CELLS)
    }

    pub(crate) fn with_height_cells(
        seed: u64,
        cfg: WindConfig,
        rough: &RoughnessConfig,
        cells: usize,
    ) -> Wind {
        Wind {
            heights: RefCell::new(WindHeightCache::new(seed, &cfg, cells)),
            noise: WindNoise::new(seed),
            cfg,
            drag: DragParams {
                drag: rough.roughness_drag,
                floor: rough.roughness_floor,
                blend_height: rough.blend_height,
                gust_damping: rough.gust_damping,
            },
            roughness: RefCell::new(RoughnessCache::new(seed, rough.params(), ROUGHNESS_CELLS)),
        }
    }

    /// Surface roughness `R` in `[0, 1]` at `(x, z)`.
    pub fn roughness_at(&self, x: f64, z: f64) -> f64 {
        self.roughness.borrow_mut().lookup(x, z)
    }

    /// Speed multiplier roughness gives the mean wind at the ground.
    pub fn ground_multiplier(&self, x: f64, z: f64) -> f64 {
        wind_drag::mean_multiplier(self.roughness_at(x, z), GROUND, &self.drag)
    }

    /// Height to pass to [`Wind::at`] for a caller with none: `H(x, z)` plus
    /// the configured surface offset.
    pub fn surface_height(&self, x: f64, z: f64) -> f64 {
        self.heights.borrow_mut().surface_height(x, z)
    }

    /// Wind `(dx, dz)` in blocks per second at `(x, y, z)`. `ticks` is
    /// `tick + alpha` from the client, or whole ticks from the sim.
    ///
    /// The front wind is first shaped by the terrain (channelling, shelter,
    /// exposure). Gusts then scale that speed by
    /// `1 + shelter * (max(0, 1 + gust_strength * gust) - 1)` and push it
    /// sideways (the wind rotated 90 degrees)
    /// by `shelter * direction_wobble * gust * speed`. Roughness drag comes
    /// after the terrain and scales the mean wind and the gust term, then the
    /// speed is clamped to `[speed_floor, speed_ceiling]`, keeping the
    /// direction. A zero-length wind has no direction to scale, so it stays
    /// the zero vector even when the floor is above zero.
    pub fn at(&self, x: f64, y: f64, z: f64, ticks: f64) -> (f64, f64) {
        let heights = &self.heights;
        self.at_with(|px, pz| heights.borrow_mut().lookup(px, pz), x, y, z, ticks)
    }

    /// The terrain factors [`Wind::at`] applies at `(x, y, z)`: the front
    /// wind after channelling, shelter and exposure, with the shelter and
    /// exposure factors and the channel turn, before gusts and drag.
    pub fn terrain_at(&self, x: f64, y: f64, z: f64, ticks: f64) -> TerrainWind {
        let heights = &self.heights;
        self.terrain_with(|px, pz| heights.borrow_mut().lookup(px, pz), x, y, z, ticks)
            .1
    }

    /// The `n x n` block of world-aligned texture cells with corner cell
    /// `(origin_cx, origin_cz)`, row-major (index `k * n + i` is cell
    /// `(origin_cx + i, origin_cz + k)`); cells are `texture.cell_size`
    /// blocks wide. Each cell is [`Wind::terrain_at`] at the cell centre and
    /// height `y`, reduced to its unit direction and `shelter * exposure`, so
    /// it depends only on the seed, the cell index, `y` and `ticks`.
    pub fn terrain_grid(
        &self,
        origin_cx: i32,
        origin_cz: i32,
        n: usize,
        y: f64,
        ticks: f64,
    ) -> Vec<TerrainCell> {
        self.cfg.texture.fill(origin_cx, origin_cz, n, |x, z| {
            self.terrain_at(x, y, z, ticks)
        })
    }

    /// The front wind and [`Wind::terrain_at`] over any `(H, H_wide)` source.
    fn terrain_with(
        &self,
        height: impl Fn(f64, f64) -> (f64, f64),
        x: f64,
        y: f64,
        z: f64,
        ticks: f64,
    ) -> ((f64, f64), TerrainWind) {
        let front = front_wind(&self.noise, &self.cfg, x, z, ticks);
        // The land-sea breeze (#1750), when built, is added to `front` here,
        // before `terrain_wind`, so that shelter and channelling see it.
        (front, terrain_wind_with(height, &self.cfg, front, x, y, z))
    }

    /// [`Wind::at`] over any `(H, H_wide)` source.
    fn at_with(
        &self,
        height: impl Fn(f64, f64) -> (f64, f64),
        x: f64,
        y: f64,
        z: f64,
        ticks: f64,
    ) -> (f64, f64) {
        let (front, terrain) = self.terrain_with(height, x, y, z, ticks);
        let (wx, wz) = terrain.wind;
        let gust = gust_at(&self.noise, &self.cfg, front, x, z, ticks);
        let scale = ((1.0 + self.cfg.gust_strength * gust).max(0.0) - 1.0) * terrain.shelter;
        let wob = self.cfg.direction_wobble * gust * terrain.shelter;
        let ([mx, mz], [gx, gz]) = wind_drag::apply(
            [wx, wz],
            [wx * scale - wz * wob, wz * scale + wx * wob],
            self.roughness_at(x, z),
            GROUND,
            &self.drag,
        );
        let (wx, wz) = (mx + gx, mz + gz);
        let speed = (wx * wx + wz * wz).sqrt();
        if speed == 0.0 {
            return (0.0, 0.0);
        }
        let k = speed.clamp(self.cfg.speed_floor, self.cfg.speed_ceiling) / speed;
        (wx * k, wz * k)
    }

    /// `clamp(|wind| / speed_ceiling, 0, 1)`.
    pub fn strength(&self, dx: f64, dz: f64) -> f64 {
        ((dx * dx + dz * dz).sqrt() / self.cfg.speed_ceiling).clamp(0.0, 1.0)
    }
}

/// Unit direction of a wind vector, or zero for zero wind.
pub fn direction(dx: f64, dz: f64) -> (f64, f64) {
    let len = (dx * dx + dz * dz).sqrt();
    if len == 0.0 {
        (0.0, 0.0)
    } else {
        (dx / len, dz / len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> WindConfig {
        WindConfig::default_from_data().unwrap()
    }

    fn rc() -> RoughnessConfig {
        RoughnessConfig::default_from_data().unwrap()
    }

    /// Terrain factors that pass the wind through anywhere.
    fn neutral(mut c: WindConfig) -> WindConfig {
        c.channel.strength = 0.0;
        c.shelter.floor = 1.0;
        c.exposure.gain = 0.0;
        c
    }

    fn flat(_x: f64, _z: f64) -> (f64, f64) {
        (64.0, 64.0)
    }

    /// The wind before terrain was wired in: front, gusts, drag, clamp.
    fn pre_terrain(w: &Wind, x: f64, z: f64, ticks: f64) -> (f64, f64) {
        let front = front_wind(&w.noise, &w.cfg, x, z, ticks);
        let gust = gust_at(&w.noise, &w.cfg, front, x, z, ticks);
        let scale = (1.0 + w.cfg.gust_strength * gust).max(0.0) - 1.0;
        let wob = w.cfg.direction_wobble * gust;
        let ([mx, mz], [gx, gz]) = wind_drag::apply(
            [front.0, front.1],
            [
                front.0 * scale - front.1 * wob,
                front.1 * scale + front.0 * wob,
            ],
            w.roughness_at(x, z),
            GROUND,
            &w.drag,
        );
        let (wx, wz) = (mx + gx, mz + gz);
        let speed = (wx * wx + wz * wz).sqrt();
        if speed == 0.0 {
            return (0.0, 0.0);
        }
        let k = speed.clamp(w.cfg.speed_floor, w.cfg.speed_ceiling) / speed;
        (wx * k, wz * k)
    }

    #[test]
    fn flat_ground_at_the_mean_matches_the_pre_terrain_wind() {
        let w = Wind::new(12345, cfg(), &rc());
        for (x, z, t) in grid().into_iter().step_by(17) {
            assert_eq!(w.at_with(flat, x, 64.0, z, t), pre_terrain(&w, x, z, t));
        }
    }

    /// Points and `Wind::at` values recorded before `terrain_at` existed
    /// (ticket #2401), so the split of `at` into shared pieces changes nothing.
    const GOLDEN: [((f64, f64, f64, f64), (f64, f64)); 4] = [
        (
            (-4000.0, 50.0, -3000.0, 0.0),
            (-2.491882660465466, 1.2433025280662637),
        ),
        (
            (-1046.0, 68.0, 460.0, 4000.0),
            (5.625932227819797, -5.949888646791632),
        ),
        (
            (1908.0, 59.0, 2882.0, 30000.0),
            (7.609953527091497, -7.386909805946446),
        ),
        (
            (217.0, 95.0, -1443.0, 4000.0),
            (2.6565952256471754, 11.702243451880014),
        ),
    ];

    #[test]
    fn at_values_are_unchanged() {
        let w = Wind::new(12345, cfg(), &rc());
        let got: Vec<_> = GOLDEN
            .iter()
            .map(|&((x, y, z, t), _)| w.at(x, y, z, t))
            .collect();
        let want: Vec<_> = GOLDEN.iter().map(|&(_, v)| v).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn terrain_at_is_the_wind_before_gusts_and_drag() {
        // Gusts, drag and the clamp off: `at` is exactly the terrain vector.
        let mut c = cfg();
        c.gust_strength = 0.0;
        c.direction_wobble = 0.0;
        c.speed_floor = 0.0;
        c.speed_ceiling = 1e9;
        let still = RoughnessConfig {
            roughness_drag: 0.0,
            ..rc()
        };
        let bare = Wind::new(12345, c, &still);
        let full = Wind::new(12345, cfg(), &rc());
        for (i, (x, z, t)) in grid().into_iter().step_by(23).enumerate() {
            let y = 50.0 + (i % 7) as f64 * 9.0;
            let terrain = bare.terrain_at(x, y, z, t);
            assert_eq!(bare.at(x, y, z, t), terrain.wind);
            // Under the shipped keys, gusts scaled by the returned shelter,
            // then drag and the clamp, rebuild `at` exactly.
            let got = full.terrain_at(x, y, z, t);
            assert_eq!(full.at(x, y, z, t), after_terrain(&full, &got, x, z, t));
            assert!(got.turn.abs() <= 1.0 && got.exposure > 0.0);
            // The turn is the sine of the angle from the front wind.
            let (fx, fz) = front_wind(&full.noise, &full.cfg, x, z, t);
            let (wx, wz) = got.wind;
            let (lf, lw) = ((fx * fx + fz * fz).sqrt(), (wx * wx + wz * wz).sqrt());
            if lf > full.cfg.shelter.epsilon && lw > full.cfg.shelter.epsilon {
                assert!((got.turn - (fx * wz - fz * wx) / (lf * lw)).abs() < 1e-12);
            }
        }
    }

    /// `Wind::at` rebuilt from a terrain result: gusts, drag, clamp.
    fn after_terrain(w: &Wind, t: &TerrainWind, x: f64, z: f64, ticks: f64) -> (f64, f64) {
        let front = front_wind(&w.noise, &w.cfg, x, z, ticks);
        let (wx, wz) = t.wind;
        let gust = gust_at(&w.noise, &w.cfg, front, x, z, ticks);
        let scale = ((1.0 + w.cfg.gust_strength * gust).max(0.0) - 1.0) * t.shelter;
        let wob = w.cfg.direction_wobble * gust * t.shelter;
        let ([mx, mz], [gx, gz]) = wind_drag::apply(
            [wx, wz],
            [wx * scale - wz * wob, wz * scale + wx * wob],
            w.roughness_at(x, z),
            GROUND,
            &w.drag,
        );
        let (wx, wz) = (mx + gx, mz + gz);
        let speed = (wx * wx + wz * wz).sqrt();
        if speed == 0.0 {
            return (0.0, 0.0);
        }
        let k = speed.clamp(w.cfg.speed_floor, w.cfg.speed_ceiling) / speed;
        (wx * k, wz * k)
    }

    #[test]
    fn terrain_at_cold_warm_and_evicting_caches_agree() {
        let pts: Vec<_> = grid().into_iter().step_by(41).collect();
        let y = |i: usize| 48.0 + (i % 5) as f64 * 11.0;
        let a = Wind::new(77, cfg(), &rc());
        let cold: Vec<_> = pts
            .iter()
            .enumerate()
            .map(|(i, &(x, z, t))| a.terrain_at(x, y(i), z, t))
            .collect();
        let warm: Vec<_> = pts
            .iter()
            .enumerate()
            .map(|(i, &(x, z, t))| a.terrain_at(x, y(i), z, t))
            .collect();
        assert_eq!(cold, warm);
        let tiny = Wind::with_height_cells(77, cfg(), &rc(), 1);
        for (i, &(x, z, t)) in pts.iter().enumerate().rev() {
            assert_eq!(tiny.terrain_at(x, y(i), z, t), cold[i]);
        }
    }

    #[test]
    fn terrain_grid_cells_match_terrain_at_and_overlapping_grids_agree() {
        let w = Wind::new(12345, cfg(), &rc());
        let p = w.cfg.texture;
        let (y, t) = (70.0, 4000.0);
        let a = w.terrain_grid(-7, 3, 6, y, t);
        assert_eq!(a.len(), 36);
        // A second grid shifted by (4, -2) cells shares a 2 x 4 block.
        let b = w.terrain_grid(-3, 1, 6, y, t);
        let mut shared = 0;
        for k in 0..6usize {
            for i in 0..6usize {
                let (cx, cz) = (-7 + i as i32, 3 + k as i32);
                let cell = a[k * 6 + i];
                let got = w.terrain_at(p.centre(cx), y, p.centre(cz), t);
                assert_eq!(cell, TerrainCell::from_terrain(&got));
                assert!((cell.factor - got.shelter * got.exposure).abs() < 1e-12);
                let (bi, bk) = (cx + 3, cz - 1);
                if (0..6).contains(&bi) && (0..6).contains(&bk) {
                    assert_eq!(cell, b[bk as usize * 6 + bi as usize]);
                    shared += 1;
                }
            }
        }
        assert_eq!(shared, 8);
    }

    #[test]
    fn terrain_grid_cold_warm_and_evicting_caches_agree() {
        let warm = Wind::new(77, cfg(), &rc());
        let (y, t) = (66.0, 30000.0);
        let first = warm.terrain_grid(10, -20, 12, y, t);
        assert_eq!(warm.terrain_grid(10, -20, 12, y, t), first);
        let tiny = Wind::with_height_cells(77, cfg(), &rc(), 1);
        assert_eq!(tiny.terrain_grid(10, -20, 12, y, t), first);
        assert_eq!(
            Wind::new(77, cfg(), &rc()).terrain_grid(10, -20, 12, y, t),
            first
        );
        assert!(first.iter().any(|c| c.factor != 1.0));
    }

    #[test]
    fn terrain_grid_in_calm_wind_has_no_nan() {
        let mut c = cfg();
        c.speed_scale = 0.0;
        let calm = Wind::new(12345, c, &rc());
        for cell in calm.terrain_grid(-3, -3, 8, 65.0, 0.0) {
            assert_eq!(cell.dir, (0.0, 0.0));
            assert!(cell.factor.is_finite() && cell.factor > 0.0);
        }
        let w = Wind::new(12345, cfg(), &rc());
        for cell in w.terrain_grid(-3, -3, 8, 65.0, 0.0) {
            let (dx, dz) = cell.dir;
            assert!(cell.factor.is_finite() && dx.is_finite() && dz.is_finite());
            assert!(((dx * dx + dz * dz).sqrt() - 1.0).abs() < 1e-12 || (dx, dz) == (0.0, 0.0));
        }
    }

    #[test]
    fn shelter_scales_the_gust_term() {
        // H far above y everywhere: full shelter in every direction, no
        // channelling (no slope) and no exposure (y at H_wide).
        let walled = |_x: f64, _z: f64| (100.0, 64.0);
        let floor = cfg().shelter.floor;
        let still = RoughnessConfig {
            roughness_drag: 0.0,
            ..rc()
        };
        let mut c = cfg();
        c.speed_ceiling = 1e9;
        let gusty = Wind::new(8, c.clone(), &still);
        c.gust_strength = 0.0;
        c.direction_wobble = 0.0;
        let calm = Wind::new(8, c, &still);
        for (x, z, t) in grid().into_iter().step_by(29) {
            let d = |h: &dyn Fn(f64, f64) -> (f64, f64)| {
                let (a, b) = (
                    gusty.at_with(h, x, 64.0, z, t),
                    calm.at_with(h, x, 64.0, z, t),
                );
                (a.0 - b.0, a.1 - b.1)
            };
            let (open, lee) = (d(&flat), d(&walled));
            // The lee wind is `floor` times the open wind, and its gust term
            // is scaled by `floor` again.
            let k = floor * floor;
            assert!((lee.0 - k * open.0).abs() < 1e-9 && (lee.1 - k * open.1).abs() < 1e-9);
        }
    }

    #[test]
    fn cold_warm_evicting_and_replayed_caches_agree() {
        let pts: Vec<_> = grid().into_iter().step_by(37).collect();
        let y = |i: usize| 50.0 + (i % 7) as f64 * 9.0;
        let a = Wind::new(77, cfg(), &rc());
        let cold: Vec<_> = pts
            .iter()
            .enumerate()
            .map(|(i, &(x, z, t))| a.at(x, y(i), z, t))
            .collect();
        let warm: Vec<_> = pts
            .iter()
            .enumerate()
            .map(|(i, &(x, z, t))| a.at(x, y(i), z, t))
            .collect();
        assert_eq!(cold, warm);
        let tiny = Wind::with_height_cells(77, cfg(), &rc(), 1);
        let replay = Wind::new(77, cfg(), &rc());
        for (i, &(x, z, t)) in pts.iter().enumerate().rev() {
            assert_eq!(tiny.at(x, y(i), z, t), cold[i]);
            assert_eq!(replay.at(x, y(i), z, t), cold[i]);
            assert_eq!(tiny.surface_height(x, z), replay.surface_height(x, z));
        }
    }

    fn grid() -> Vec<(f64, f64, f64)> {
        let mut v = Vec::new();
        for i in 0..40 {
            for j in 0..40 {
                for t in [0.0, 4000.0, 30000.0] {
                    v.push((i as f64 * 211.0 - 4000.0, j as f64 * 173.0 - 3000.0, t));
                }
            }
        }
        v
    }

    #[test]
    fn speeds_stay_in_range_with_calm_and_storm() {
        let w = Wind::new(12345, cfg(), &rc());
        let c = cfg();
        let (mut calm, mut storm) = (false, false);
        for (x, z, t) in grid() {
            let (dx, dz) = w.at(x, w.surface_height(x, z), z, t);
            let s = (dx * dx + dz * dz).sqrt();
            assert!(s >= c.speed_floor - 1e-9 && s <= c.speed_ceiling + 1e-9);
            calm |= s <= c.speed_floor + 0.1 * c.speed_ceiling;
            storm |= s >= c.speed_ceiling - 1e-9;
        }
        assert!(calm && storm, "calm {calm} storm {storm}");
    }

    #[test]
    fn no_gusts_means_front_only_wind() {
        let mut c = neutral(cfg());
        c.gust_strength = 0.0;
        c.direction_wobble = 0.0;
        let w = Wind::new(5, c.clone(), &rc());
        for (x, z, t) in grid().into_iter().step_by(13) {
            let f = front_wind(&w.noise, &c, x, z, t);
            let m = w.ground_multiplier(x, z);
            let (dx, dz) = w.at(x, 70.0, z, t);
            let s = (f.0 * f.0 + f.1 * f.1).sqrt() * m;
            let k = if s > 0.0 {
                s.clamp(c.speed_floor, c.speed_ceiling) / s
            } else {
                0.0
            };
            assert!((dx - f.0 * m * k).abs() < 1e-9 && (dz - f.1 * m * k).abs() < 1e-9);
        }
    }

    #[test]
    fn gusts_vary_by_place_and_drift_with_the_wind() {
        let w = Wind::new(12345, neutral(cfg()), &rc());
        let mut c = neutral(cfg());
        c.gust_strength = 0.0;
        c.direction_wobble = 0.0;
        let calm = Wind::new(12345, c, &rc());
        let (mut differs, mut drifts) = (0, 0);
        for i in 0..20 {
            let (x, z, t) = (i as f64 * 53.0, 17.0 * i as f64, 100.0);
            let g = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0, p.1 - q.1);
            let a = g(w.at(x, 70.0, z, t), calm.at(x, 70.0, z, t));
            let b = g(w.at(x + 40.0, 70.0, z, t), calm.at(x + 40.0, 70.0, z, t));
            differs += (a != b) as u32;
            // Advect by the local front wind: the gust offset moves with it.
            let f = front_wind(&w.noise, &w.cfg, x, z, t);
            let secs = 50.0 * crate::clock::TICK_SECONDS;
            let ga = gust_at(&w.noise, &w.cfg, f, x, z, t);
            let gb = gust_at(
                &w.noise,
                &w.cfg,
                f,
                x + f.0 * secs,
                z + f.1 * secs,
                t + 50.0,
            );
            drifts += ((ga - gb).abs() < 1e-9) as u32;
        }
        assert!(differs > 10 && drifts == 20);
    }

    #[test]
    fn replay_and_query_order_agree() {
        let (a, b) = (Wind::new(9, cfg(), &rc()), Wind::new(9, cfg(), &rc()));
        let pts = grid();
        let fwd: Vec<_> = pts
            .iter()
            .map(|&(x, z, t)| a.at(x, a.surface_height(x, z), z, t))
            .collect();
        let mut rev: Vec<_> = pts
            .iter()
            .rev()
            .map(|&(x, z, t)| b.at(x, b.surface_height(x, z), z, t))
            .collect();
        rev.reverse();
        assert_eq!(fwd, rev);
    }

    #[test]
    fn floor_raises_calm_and_ceiling_keeps_direction() {
        let calm = || {
            let mut c = neutral(cfg());
            c.gust_strength = 0.0;
            c.direction_wobble = 0.0;
            c
        };
        let raw = Wind::new(3, calm(), &rc());
        let mut c = calm();
        c.speed_floor = 2.0;
        let floored = Wind::new(3, c, &rc());
        let mut c = calm();
        c.speed_ceiling = 0.5;
        let capped = Wind::new(3, c, &rc());
        for (x, z, t) in grid().into_iter().step_by(7) {
            let (rx, rz) = front_wind(&raw.noise, &raw.cfg, x, z, t);
            let rs = (rx * rx + rz * rz).sqrt();
            let (fx, fz) = floored.at(x, 70.0, z, t);
            let fs = (fx * fx + fz * fz).sqrt();
            let (cx, cz) = capped.at(x, 70.0, z, t);
            let cs = (cx * cx + cz * cz).sqrt();
            if rs > 0.0 {
                assert!(fs >= 2.0 - 1e-9);
                assert!(cs <= 0.5 + 1e-9);
                let (d0, d1, d2) = (direction(rx, rz), direction(fx, fz), direction(cx, cz));
                assert!((d0.0 - d1.0).abs() < 1e-9 && (d0.1 - d1.1).abs() < 1e-9);
                assert!((d0.0 - d2.0).abs() < 1e-9 && (d0.1 - d2.1).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn strength_and_direction_are_bounded() {
        let w = Wind::new(1, cfg(), &rc());
        for (x, z, t) in grid().into_iter().step_by(11) {
            let (dx, dz) = w.at(x, w.surface_height(x, z), z, t);
            assert!((0.0..=1.0).contains(&w.strength(dx, dz)));
            let (ux, uz) = direction(dx, dz);
            assert!(((ux * ux + uz * uz).sqrt() - 1.0).abs() < 1e-9 || (ux, uz) == (0.0, 0.0));
        }
        assert_eq!(direction(0.0, 0.0), (0.0, 0.0));
        assert_eq!(w.strength(100.0, 0.0), 1.0);
        assert_eq!(w.strength(0.0, 0.0), 0.0);
    }
}
