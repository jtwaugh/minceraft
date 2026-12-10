//! Time one fill of the per-cell wind texture grid (`Wind::terrain_grid`),
//! cold (height cells not yet cached) and warm.
//!
//! cargo run -p game --profile bench-native --example wind_grid -- [seed] [cx] [cz]

use std::time::Instant;

use game::wind_config::WindConfig;
use game::wind_field::Wind;
use game::wind_roughness_config::RoughnessConfig;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(12345);
    let cx: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let cz: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let cfg = WindConfig::default_from_data().unwrap();
    let rough = RoughnessConfig::default_from_data().unwrap();
    let n = cfg.texture.width as usize;
    let (y, ticks) = (70.0, 4000.0);
    let w = Wind::new(seed, cfg.clone(), &rough);
    let t = Instant::now();
    let cold = w.terrain_grid(cx, cz, n, y, ticks);
    let cold_ms = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let warm = w.terrain_grid(cx, cz, n, y, ticks);
    let warm_ms = t.elapsed().as_secs_f64() * 1e3;
    assert_eq!(cold, warm);
    println!(
        "terrain_grid {n}x{n} cells of {} blocks: cold {cold_ms:.2} ms, warm {warm_ms:.2} ms",
        cfg.texture.cell_size
    );
}
