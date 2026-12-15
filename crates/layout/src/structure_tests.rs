use super::*;
use std::collections::BTreeSet;
use terrain::Block;

type Cell = (i32, i32, i32, u8);

fn set(c: Vec<Cell>) -> BTreeSet<Cell> {
    c.into_iter().collect()
}

/// Quarter turn about the origin `o`: (dx, dz) -> (-dz, dx).
fn turn(c: &BTreeSet<Cell>, o: [i32; 3]) -> BTreeSet<Cell> {
    c.iter()
        .map(|&(x, y, z, b)| (o[0] - (z - o[2]), y, o[2] + (x - o[0]), b))
        .collect()
}

const ORIGIN: [i32; 3] = [100, 63, -40];

#[test]
fn raft_start_cells() {
    let s = Structure::raft_start();
    assert!(s.raft);
    let cells = s.cells(ORIGIN, 0);
    assert_eq!(cells.len(), 50);
    let count = |b: Block| cells.iter().filter(|c| c.3 == b as u8).count();
    assert_eq!(count(Block::RaftPlanks), 25);
    assert_eq!(count(Block::ButcherBlock), 1);
    assert_eq!(count(Block::Griddle), 1);
    assert_eq!(count(Block::Crate), 0);
    assert_eq!(count(Block::Chest), 2);
    assert_eq!(count(Block::Counter), 2);
    assert_eq!(count(Block::PlateRack), 1);
    assert_eq!(count(Block::ServingHatch), 1);
    assert_eq!(count(Block::Air), 17);
    assert_eq!(s.solid_cells(ORIGIN, 0).len(), 33);
    // Offset by (-2, 0, -2): chests at (1,0) and (3,0), B (0,2), G (4,2),
    // counters (0,4) and (4,4), plate rack (1,4); the x = 2 column of the
    // +Z edge stays free so the spawn can climb aboard.
    let has = |x, z, b: Block| cells.contains(&(x, 64, z, b as u8));
    assert!(has(99, -42, Block::Chest) && has(101, -42, Block::Chest));
    assert!(has(98, -40, Block::ButcherBlock) && has(102, -40, Block::Griddle));
    assert!(has(98, -38, Block::Counter) && has(102, -38, Block::Counter));
    assert!(has(99, -38, Block::PlateRack) && has(100, -38, Block::Air));
    assert!(has(100, -39, Block::ServingHatch));
    // Each chest's +Z face points at a free deck cell.
    assert!(has(99, -41, Block::Air) && has(101, -41, Block::Air));
}

#[test]
fn rotation_turns_the_cell_set() {
    let s = Structure::raft_start();
    let mut expect = set(s.cells(ORIGIN, 0));
    for r in 1..=4u8 {
        expect = turn(&expect, ORIGIN);
        assert_eq!(set(s.cells(ORIGIN, r % 4)), expect, "rotation {r}");
    }
    assert_eq!(set(s.cells(ORIGIN, 4)), set(s.cells(ORIGIN, 0)));
}

#[test]
fn cells_are_pure() {
    let s = Structure::raft_start();
    assert_eq!(s.cells(ORIGIN, 3), s.cells(ORIGIN, 3));
    assert_eq!(s.cells(ORIGIN, 1), Structure::raft_start().cells(ORIGIN, 1));
}

/// `raft_start` (origin_offset [-2, 0, -2]) with markers on asymmetric cells.
fn marked() -> Structure {
    let mut s = Structure::raft_start();
    s.connectors = vec![
        Connector {
            cell: [4, 1, 1],
            facing: Facing::PosX,
            pool: Pool::Boardwalks,
        },
        Connector {
            cell: [0, 1, 3],
            facing: Facing::NegZ,
            pool: Pool::Caps,
        },
    ];
    s.spawns = vec![[1, 1, 0], [3, 1, 4]];
    s
}

/// The world cell `cells` gives template cell `c`.
fn block_at(s: &Structure, c: [i32; 3], r: u8) -> [i32; 3] {
    let [sx, _, sz] = s.size;
    let (x, y, z, _) = s.cells(ORIGIN, r)[((c[1] * sz + c[2]) * sx + c[0]) as usize];
    [x, y, z]
}

#[test]
fn markers_land_on_their_blocks() {
    let s = marked();
    assert_ne!(s.origin_offset, [0, 0, 0]);
    for r in 0..4u8 {
        let conns = s.connectors_at(ORIGIN, r);
        for (placed, c) in conns.iter().zip(&s.connectors) {
            assert_eq!(placed.cell, block_at(&s, c.cell, r), "rotation {r}");
            assert_eq!(placed.pool, c.pool);
        }
        let spawns = s.spawns_at(ORIGIN, r);
        for (placed, &c) in spawns.iter().zip(&s.spawns) {
            assert_eq!(*placed, block_at(&s, c, r), "rotation {r}");
        }
        assert_eq!(spawns.len(), 2);
    }
    // Rotation 1 by hand: [4,1,1] -> offset (2, -1) -> (1, 2).
    assert_eq!(s.connectors_at(ORIGIN, 1)[0].cell, [101, 64, -38]);
}

#[test]
fn facings_turn_a_quarter_per_rotation() {
    let s = marked();
    let facings = |r| {
        s.connectors_at(ORIGIN, r)
            .iter()
            .map(|c| c.facing)
            .collect::<Vec<_>>()
    };
    assert_eq!(facings(0), [Facing::PosX, Facing::NegZ]);
    assert_eq!(facings(1), [Facing::PosZ, Facing::PosX]);
    assert_eq!(facings(2), [Facing::NegX, Facing::PosZ]);
    assert_eq!(facings(3), [Facing::NegZ, Facing::NegX]);
    assert_eq!(facings(4), facings(0));
    assert_eq!(s.connectors_at(ORIGIN, 4), s.connectors_at(ORIGIN, 0));
}

#[test]
fn facing_matches_the_turned_offset() {
    let step = |f| match f {
        Facing::PosX => (1, 0),
        Facing::NegX => (-1, 0),
        Facing::PosZ => (0, 1),
        Facing::NegZ => (0, -1),
    };
    let s = marked();
    for r in 0..4u8 {
        for (placed, c) in s.connectors_at(ORIGIN, r).iter().zip(&s.connectors) {
            let (mut dx, mut dz) = step(c.facing);
            for _ in 0..r {
                (dx, dz) = (-dz, dx);
            }
            assert_eq!(step(placed.facing), (dx, dz), "rotation {r}");
        }
    }
}

#[test]
fn rotation_allowed_reads_the_list() {
    let mut s = Structure::raft_start();
    assert!((0..8).all(|r| s.rotation_allowed(r)));
    assert!(s.connectors_at(ORIGIN, 1).is_empty() && s.spawns_at(ORIGIN, 1).is_empty());
    s.rotations = vec![0, 2];
    assert!(s.rotation_allowed(0) && s.rotation_allowed(2) && s.rotation_allowed(6));
    assert!(!s.rotation_allowed(1) && !s.rotation_allowed(3) && !s.rotation_allowed(5));
}

#[cfg(feature = "toml-io")]
#[test]
fn asymmetric_template_rotates_offsets() {
    let s = Structure::parse(
        "size=[2,1,1]\norigin_offset=[0,0,0]\npalette={ A=\"stone\", B=\"dirt\" }\nlayers=[[\"AB\"]]\n",
    )
    .unwrap();
    assert_eq!(
        set(s.cells([0, 0, 0], 1)),
        BTreeSet::from([(0, 0, 0, Block::Stone as u8), (0, 0, 1, Block::Dirt as u8)])
    );
}

#[cfg(feature = "toml-io")]
fn with(size: &str, palette: &str, layers: &str) -> String {
    format!("size={size}\norigin_offset=[0,0,0]\npalette={palette}\nlayers={layers}\n")
}

#[cfg(feature = "toml-io")]
#[test]
fn bad_templates_are_rejected() {
    let p = "{ A = \"stone\", \".\" = \"air\" }";
    assert!(Structure::parse(&with("[2,1,1]", p, "[[\"AA\"]]")).is_ok());
    assert!(matches!(
        Structure::parse(&with("[2,1,1]", "{ A = \"nope\" }", "[[\"AA\"]]")),
        Err(StructureError::UnknownBlock(_))
    ));
    assert!(matches!(
        Structure::parse(&with("[2,1,1]", p, "[[\"AAA\"]]")),
        Err(StructureError::RowLength { .. })
    ));
    assert!(matches!(
        Structure::parse(&with("[2,1,1]", p, "[[\"AA\",\"AA\"]]")),
        Err(StructureError::RowCount { .. })
    ));
    assert!(matches!(
        Structure::parse(&with("[2,2,1]", p, "[[\"AA\"]]")),
        Err(StructureError::LayerCount { .. })
    ));
    assert!(matches!(
        Structure::parse(&with("[2,1,1]", p, "[[\"AZ\"]]")),
        Err(StructureError::UnknownSymbol('Z'))
    ));
    assert!(Structure::parse(&with("[0,1,1]", p, "[[\"\"]]")).is_err());
}

#[test]
fn structure_error_display_is_readable() {
    let cases = [
        (StructureError::Toml("bad".into()), vec!["TOML", "bad"]),
        (StructureError::Field("size"), vec!["`size`"]),
        (StructureError::BadPaletteKey("ab".into()), vec!["\"ab\""]),
        (StructureError::UnknownBlock("mud".into()), vec!["`mud`"]),
        (StructureError::UnknownSymbol('Z'), vec!["'Z'"]),
        (
            StructureError::LayerCount {
                expected: 3,
                found: 5,
            },
            vec!["3", "5", "layers"],
        ),
        (
            StructureError::RowCount {
                layer: 2,
                expected: 4,
                found: 7,
            },
            vec!["layer 2", "7", "4"],
        ),
        (
            StructureError::RowLength {
                layer: 1,
                row: 6,
                expected: 8,
                found: 9,
            },
            vec!["layer 1", "row 6", "9", "8"],
        ),
    ];
    for (err, keys) in cases {
        let text = err.to_string();
        assert!(!text.contains(" { "), "debug-style output: {text}");
        for k in keys {
            assert!(text.contains(k), "{text:?} lacks {k:?}");
        }
    }
}

#[test]
fn village_templates_match_the_directory() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/structures/villages"
    );
    let files = crate::structure_dir::template_files(dir.as_ref()).unwrap();
    let list = Structure::village_templates();
    let names: Vec<&str> = list.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        names,
        files.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>()
    );
    assert!(names.windows(2).all(|w| w[0] < w[1]), "{names:?}");
    for (name, s) in &list {
        assert_eq!(Structure::named(name).as_ref(), Some(s), "{name}");
    }
    assert_eq!(
        Structure::named("raft_start"),
        Some(Structure::raft_start())
    );
    assert_eq!(Structure::named("no_such_piece"), None);
}

#[test]
fn template_files_are_sorted_toml_only() {
    let dir = std::env::temp_dir().join(format!("layout-villages-{}", std::process::id()));
    let missing = crate::structure_dir::template_files(&dir.join("missing")).unwrap();
    assert!(missing.is_empty());
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plaza_b.toml", "dock.toml", "notes.txt", "plaza_a.toml"] {
        std::fs::write(dir.join(f), "").unwrap();
    }
    let files = crate::structure_dir::template_files(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["dock", "plaza_a", "plaza_b"]);
    assert!(files[0].1.ends_with("dock.toml"));
}

#[cfg(feature = "toml-io")]
#[test]
fn baked_templates_are_found_by_name_with_their_village_data() {
    use crate::structure::{find, StaticStructure};
    let parsed = Structure::parse(
        "size=[2,2,1]\norigin_offset=[0,0,0]\nkind=\"dock\"\nrotation=[0,2]\n\
         palette={ A=\"stone\", \".\"=\"air\" }\nlayers=[[\"AA\"],[\"..\"]]\n\
         connectors=[{ cell=[1,1,0], facing=\"+x\", pool=\"boardwalks\" }]\n\
         spawns=[{ kind=\"villager\", cell=[0,1,0] }]\n",
    )
    .unwrap();
    // What build.rs would emit for each template.
    let bake = |s: &Structure| StaticStructure {
        size: s.size,
        origin_offset: s.origin_offset,
        raft: s.raft,
        blocks: s
            .cells([0; 3], 0)
            .iter()
            .map(|c| c.3)
            .collect::<Vec<_>>()
            .leak(),
        kind: s.kind,
        connectors: s.connectors.clone().leak(),
        spawns: s.spawns.clone().leak(),
        rotations: s.rotations.clone().leak(),
    };
    let statics = [
        ("cap", bake(&Structure::raft_start())),
        ("dock", bake(&parsed)),
    ];
    let found = find(&statics, "dock").unwrap();
    assert_eq!(found.kind, Some(PieceKind::Dock));
    assert_eq!(found.rotations, [0, 2]);
    assert_eq!(found.spawns, [[0, 1, 0]]);
    let c = Connector {
        cell: [1, 1, 0],
        facing: Facing::PosX,
        pool: Pool::Boardwalks,
    };
    assert_eq!(found.connectors, [c]);
    assert_eq!(found, parsed);
    assert_eq!(find(&statics, "cap"), Some(Structure::raft_start()));
    assert!(find(&statics, "plaza").is_none());
}
