//! World-aligned per-cell terrain wind for the client's wind texture.
//! See docs/design/terrain-wind-shelter.md Phase B (wind option B texture).
//!
//! The fronts are the same across the view, so a cell holds only what the
//! terrain does to them: the channelled unit direction and the speed factor
//! `shelter * exposure`, both taken at the cell centre. Cells are indexed in
//! world space (`floor(x / cell_size)`), so a cell's value depends only on
//! the seed, its index, the height and the time, never on which grid it was
//! filled for. Only `+ - * /`, `floor` and `sqrt` are used.

use crate::wind_field::direction;
use crate::wind_terrain::TerrainWind;

/// Texture grid keys from `data/wind.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridParams {
    /// Edge of one texture cell, blocks (a positive whole number).
    pub cell_size: i32,
    /// Cells along one edge of the client's grid (positive).
    pub width: i32,
}

/// One texture cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainCell {
    /// Unit direction of the channelled wind, or zero in calm wind.
    pub dir: (f64, f64),
    /// `shelter * exposure`: the speed factor on the fronts wind.
    pub factor: f64,
}

impl TerrainCell {
    pub fn from_terrain(t: &TerrainWind) -> TerrainCell {
        TerrainCell {
            dir: direction(t.wind.0, t.wind.1),
            factor: t.shelter * t.exposure,
        }
    }
}

impl GridParams {
    /// Index of the cell holding world coordinate `v` along one axis.
    pub fn cell_of(&self, v: f64) -> i32 {
        (v / self.cell_size as f64).floor() as i32
    }

    /// World coordinate of the centre of cell `c` along one axis.
    pub fn centre(&self, c: i32) -> f64 {
        (c as f64 + 0.5) * self.cell_size as f64
    }

    /// The `n x n` block of cells with corner `(origin_cx, origin_cz)`,
    /// row-major: index `k * n + i` is cell `(origin_cx + i, origin_cz + k)`.
    /// `terrain` is the terrain wind at a world `(x, z)`.
    pub fn fill(
        &self,
        origin_cx: i32,
        origin_cz: i32,
        n: usize,
        terrain: impl Fn(f64, f64) -> TerrainWind,
    ) -> Vec<TerrainCell> {
        let mut cells = Vec::with_capacity(n * n);
        for k in 0..n as i32 {
            let z = self.centre(origin_cz + k);
            for i in 0..n as i32 {
                let x = self.centre(origin_cx + i);
                cells.push(TerrainCell::from_terrain(&terrain(x, z)));
            }
        }
        cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: GridParams = GridParams {
        cell_size: 8,
        width: 32,
    };

    #[test]
    fn centres_sit_in_their_cells() {
        for c in [-9, -1, 0, 1, 37] {
            let x = P.centre(c);
            assert_eq!(P.cell_of(x), c);
            assert_eq!(P.cell_of(x - 3.999), c);
            assert_eq!(P.cell_of(x + 3.999), c);
            assert_eq!(P.cell_of(x + 4.0), c + 1);
        }
        assert_eq!(P.cell_of(-0.001), -1);
        assert_eq!(P.cell_of(0.0), 0);
    }

    #[test]
    fn fill_is_row_major_from_the_corner() {
        let t = |x: f64, z: f64| TerrainWind {
            wind: (x, z),
            shelter: 0.5,
            exposure: x,
            turn: 0.0,
        };
        let g = P.fill(-2, 5, 3, t);
        assert_eq!(g.len(), 9);
        for k in 0..3 {
            for i in 0..3 {
                let (x, z) = (P.centre(-2 + i as i32), P.centre(5 + k as i32));
                let want = TerrainCell::from_terrain(&t(x, z));
                assert_eq!(g[k * 3 + i], want);
                assert_eq!(want.factor, 0.5 * x);
                let (dx, dz) = want.dir;
                assert!((dx * dx + dz * dz - 1.0).abs() < 1e-12);
            }
        }
        assert!(P.fill(0, 0, 0, t).is_empty());
    }

    #[test]
    fn calm_cell_has_zero_direction_and_finite_factor() {
        let calm = TerrainWind {
            wind: (0.0, 0.0),
            shelter: 0.3,
            exposure: 1.2,
            turn: 0.0,
        };
        let c = TerrainCell::from_terrain(&calm);
        assert_eq!(c.dir, (0.0, 0.0));
        assert!((c.factor - 0.36).abs() < 1e-12);
    }
}
