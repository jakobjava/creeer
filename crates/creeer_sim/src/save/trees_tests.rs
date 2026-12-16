//! Version 11 (G1.7): what was done to the trees kept exactly; an earlier save has every tree
//! whole.

use crate::save::tests::scene;
use crate::save::{Save, SavedTrees};
use crate::trees::{Cut, Part};

const V11: &[u8] = include_bytes!("fixtures/v11_g1_world.bin");

/// The fixtures' scene with a tree cut into, one down, its part the scene's first body (on its
/// hinge, its second node's branches limbed), and a cut across it begun.
fn trees_scene() -> Save {
    let mut save = scene();
    let first = save.entities[0].0;
    let mut cut = Cut::at(0.6);
    cut.chop(0.3, 0.002);
    cut.chop(2.9, 0.0005);
    save.trees = SavedTrees {
        cuts: vec![((1 << 62) | 5, cut.clone())],
        down: vec![((1 << 62) | 9, 0.55)],
        pieces: Vec::new(),
        hinge_pivots: Vec::new(),
        stems: Vec::new(),
        hinge_strengths: Vec::new(),
        roots: Vec::new(),
        parts: vec![(
            first,
            Part {
                species: 1,
                seed: 0x1234_5678_9abc,
                dbh: 0.27,
                from: 0.55,
                to: 21.3,
                cut: vec![0, 2, 1],
            },
        )],
        hinged: vec![first],
        trunks: 0,
        cut_counters: vec![(first, cut)],
        node_counters: vec![(first, 3, 1.5e-5)],
        cells: vec![0x1234_5678, 0x2_0000_0005],
        pending: vec![0x77],
        edits: 2,
        bonds: Vec::new(),
        foliage: Vec::new(),
    };
    save
}

#[test]
#[ignore = "slow: writes the version 11 fixture; tool run by hand only on a format change — overwrites the committed fixture bytes"]
fn write_v11_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v11_g1_world.bin"
    );
    std::fs::write(path, trees_scene().to_bytes()).unwrap();
}

#[test]
fn node_bonds_round_trip_and_old_saves_have_none() {
    use creeer_math::glam::DVec3;
    let mut save = scene();
    let bond = (
        7,
        9,
        1.25,
        DVec3::new(0.1, -0.2, 3.0),
        DVec3::new(0.0, 0.0, -0.05),
        842.5,
        0.031,
    );
    save.trees.bonds = vec![bond];
    save.trees.foliage = vec![(9, 4242)];
    let back = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(back.trees.bonds, vec![bond]);
    assert_eq!(back.trees.foliage, vec![(9, 4242)]);
    // A pre-v24 save (no trailing bonds) reads with none, as the v11 fixture does above.
    assert!(trees_scene().trees.bonds.is_empty());
}

/// Audit save-net m3: a `TREE` section holding only one field must survive
/// `Save::to_bytes`/`from_bytes` — the section is written iff `is_empty` is
/// false, so every field of `SavedTrees` must feed the predicate.
fn trees_round_trip(trees: SavedTrees) -> SavedTrees {
    let mut save = scene();
    save.trees = trees;
    Save::from_bytes(&save.to_bytes()).unwrap().trees
}

#[test]
fn a_trees_section_with_only_edits_seen_round_trips() {
    let trees = SavedTrees {
        edits: 7,
        ..SavedTrees::default()
    };
    assert_eq!(trees_round_trip(trees.clone()), trees);
}

#[test]
fn a_trees_section_with_only_hinged_round_trips() {
    let trees = SavedTrees {
        hinged: vec![42],
        ..SavedTrees::default()
    };
    assert_eq!(trees_round_trip(trees.clone()), trees);
}

#[test]
fn a_trees_section_with_only_cut_counters_round_trips() {
    let trees = SavedTrees {
        cut_counters: vec![(42, Cut::at(0.6))],
        ..SavedTrees::default()
    };
    assert_eq!(trees_round_trip(trees.clone()), trees);
}

#[test]
fn a_trees_section_with_only_node_counters_round_trips() {
    let trees = SavedTrees {
        node_counters: vec![(42, 3, 1.5e-5)],
        ..SavedTrees::default()
    };
    assert_eq!(trees_round_trip(trees.clone()), trees);
}

#[test]
fn an_all_default_trees_section_still_round_trips_empty() {
    assert!(SavedTrees::default().is_empty());
    assert_eq!(
        trees_round_trip(SavedTrees::default()),
        SavedTrees::default()
    );
}

#[test]
fn the_version_11_fixture_keeps_its_trees_exactly() {
    let save = crate::save::decoded::reads_as_before("v11_g1_world");
    // Re-saved in today's format, it is its reference (`decoded.rs`).
    assert_eq!(save.trees, trees_scene().trees);
    // Saves of earlier versions have every tree whole.
    assert!(
        Save::from_bytes(&scene().to_bytes())
            .unwrap()
            .trees
            .is_empty()
    );
    for cut in [V11.len() - 1, V11.len() - 20] {
        assert!(Save::from_bytes(&V11[..cut]).is_err(), "cut at {cut}");
    }
}
