use super::*;

fn level_layout(seed: u64) -> Layout {
    build_layout(&WorldConfig { seed }, &[default_v0_level(seed)])
}

fn warm() -> ClimateBias {
    ClimateBias::Radial {
        center: (0.0, 0.0),
        r_inner: 1.0e6,
        r_outer: 2.0e6,
        d_temp: 1.0,
        d_humid: 0.0,
    }
}

fn assert_exactly_one(l: &Layout, x0: i32, z0: i32) -> usize {
    let m = l.habitat_map(x0, z0, 96, 96);
    let rules = Habitats::shipped().rules.len();
    let mut water = 0;
    for i in 0..m.habitat.len() {
        if m.derived.water_depth[i] == 0 {
            assert_eq!(m.habitat[i], NO_HABITAT);
        } else {
            water += 1;
            assert!((m.habitat[i] as usize) < rules);
        }
    }
    water
}

fn channel_layout(seed: u64) -> Layout {
    let mut l = level_layout(seed);
    l.density.push(DensityTerm::Channel {
        points: vec![(-60.0, 40.0), (0.0, 50.0), (60.0, 40.0)],
        half_width: 6.0,
        falloff: 8.0,
        depth_below_sea: 12.0,
        clear_above: 8,
    });
    l
}

#[test]
fn water_has_one_habitat_land_none() {
    let mut water = 0;
    for seed in [1, 2, 12345, 99] {
        water += assert_exactly_one(
            &Layout {
                seed,
                ..Layout::default()
            },
            -40,
            -40,
        );
        water += assert_exactly_one(&level_layout(seed), -40, -40);
    }
    water += assert_exactly_one(&channel_layout(3), -40, -40);
    let mut biased = channel_layout(7);
    biased.climate.push(warm());
    water += assert_exactly_one(&biased, -40, -40);
    assert!(water > 0);
}

#[test]
fn bias_changes_temperature_and_yields_warm_shallows() {
    let id = Habitats::shipped().id_of("warm_shallows").unwrap().0 as u8;
    let sand = terrain::Block::Sand as u8;
    let mut flipped = false;
    for seed in 0..40u64 {
        let plain = Layout {
            seed,
            ..Layout::default()
        };
        let hot = Layout {
            climate: vec![warm()],
            ..plain.clone()
        };
        let (p, h) = (
            plain.habitat_map(-64, -64, 128, 128),
            hot.habitat_map(-64, -64, 128, 128),
        );
        assert!(h
            .temperature
            .iter()
            .zip(&p.temperature)
            .all(|(a, b)| a >= b));
        let m = &h.derived;
        for i in 0..h.habitat.len() {
            let shallow_sand = m.water_depth[i] != 0
                && m.water_depth[i] <= 6
                && m.bottom_block[i] == sand
                && !m.frozen[i];
            if shallow_sand {
                assert_eq!(h.habitat[i], id);
                flipped |= p.habitat[i] != id;
            }
        }
        if flipped {
            return;
        }
    }
    panic!("no column where the warm bias creates warm_shallows");
}

#[test]
fn overlapping_regions_agree() {
    let mut l = level_layout(5);
    l.climate.push(warm());
    let a = l.habitat_map(-30, -20, 90, 70);
    let b = l.habitat_map(10, 0, 40, 100);
    for z in 0..70i32 {
        for x in 0..90i32 {
            let (wx, wz) = (x - 30, z - 20);
            let (bx, bz) = (wx - 10, wz);
            if (0..40).contains(&bx) && (0..100).contains(&bz) {
                let ia = (z * 90 + x) as usize;
                let ib = (bz * 40 + bx) as usize;
                assert_eq!(a.habitat[ia], b.habitat[ib], "at {wx},{wz}");
                assert_eq!(a.temperature[ia], b.temperature[ib]);
                assert_eq!(a.derived.shore_distance[ia], b.derived.shore_distance[ib]);
            }
        }
    }
}

#[test]
fn habitats_appear_across_seeds_and_warm_shallows_are_warm() {
    let habitats = Habitats::shipped();
    let temp_min = habitats.rules[habitats.id_of("warm_shallows").unwrap().0]
        .temp_min
        .expect("warm_shallows sets temp_min");
    let mut seen = vec![false; habitats.rules.len()];
    for seed in 1..=60 {
        let l = level_layout(seed);
        let m = l.habitat_map_with(&habitats, -48, -48, 96, 96);
        for (i, &h) in m.habitat.iter().enumerate() {
            if h == NO_HABITAT {
                continue;
            }
            seen[h as usize] = true;
            if habitats.name(HabitatId(h as usize)) == "warm_shallows" {
                assert!(
                    f64::from(m.temperature[i]) >= temp_min,
                    "seed {seed}: warm_shallows at {} is {}",
                    i,
                    m.temperature[i]
                );
            }
        }
    }
    // deep_water is left out until #94 is decided.
    for name in [
        "frozen",
        "warm_shallows",
        "rocky_shore",
        "cold_open",
        "temperate_open",
    ] {
        assert!(
            seen[habitats.id_of(name).unwrap().0],
            "{name} never appears"
        );
    }
}

#[test]
fn band_columns_classify_broken_ice_and_agree_across_regions() {
    let mut band = 0;
    for seed in 0..12u64 {
        let mut l = level_layout(seed);
        l.climate.push(ClimateBias::Radial {
            center: (0.0, 0.0),
            r_inner: 1.0e6,
            r_outer: 2.0e6,
            d_temp: -0.4,
            d_humid: 0.0,
        });
        let h = Habitats::shipped();
        let (frozen, broken) = (
            h.id_of("frozen").unwrap().0,
            h.id_of("broken_ice").unwrap().0,
        );
        let big = l.habitat_map(-64, -64, 128, 128);
        for i in 0..big.habitat.len() {
            if big.derived.water_depth[i] == 0 {
                continue;
            }
            let t = f64::from(big.temperature[i]);
            let in_band =
                !big.derived.frozen[i] && (terrain::data::SEA_ICE_T_ICE..0.5).contains(&t);
            band += in_band as u32;
            assert_eq!(usize::from(big.habitat[i]) == broken, in_band);
            assert_eq!(usize::from(big.habitat[i]) == frozen, big.derived.frozen[i]);
        }
        let small = l.habitat_map(-20, -10, 64, 64);
        for z in 0..64usize {
            for x in 0..64usize {
                let (i, j) = ((z + 54) * 128 + x + 44, z * 64 + x);
                assert_eq!(big.habitat[i], small.habitat[j], "({x},{z})");
            }
        }
    }
    assert!(band > 0, "no band columns in any window");
}

fn cold_level(seed: u64, band: bool) -> Layout {
    let mut l = level_layout(seed);
    l.sea_ice_band = band;
    l.climate.push(ClimateBias::Radial {
        center: (0.0, 0.0),
        r_inner: 1.0e6,
        r_outer: 2.0e6,
        d_temp: -0.4,
        d_humid: 0.0,
    });
    l
}

#[test]
fn band_switch_off_has_no_broken_ice_column() {
    let h = Habitats::shipped();
    let broken = h.id_of("broken_ice").unwrap().0;
    let (mut band_cols, mut frozen_cols) = (0, 0);
    for seed in 0..12u64 {
        let on = cold_level(seed, true).habitat_map(-64, -64, 128, 128);
        let off = cold_level(seed, false).habitat_map(-64, -64, 128, 128);
        for i in 0..on.habitat.len() {
            assert!(usize::from(off.habitat[i]) != broken, "seed {seed} col {i}");
            if usize::from(on.habitat[i]) == broken {
                band_cols += 1;
            }
            if on.derived.frozen[i] {
                frozen_cols += 1;
                assert_eq!(usize::from(on.habitat[i]), h.id_of("frozen").unwrap().0);
            }
        }
    }
    assert!(
        band_cols > 0 && frozen_cols > 0,
        "{band_cols} {frozen_cols}"
    );
}
