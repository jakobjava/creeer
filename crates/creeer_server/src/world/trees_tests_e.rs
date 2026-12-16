//! Crowned-solid save/load acceptance (W3-7 continuation): legacy-part migration
//! honouring its cut list, hinge pivots across a save, and a loaded crown
//! rebuilt as one compound body with its bonds.

use super::trees_tests::{axehand, wait};
use super::trees_tests_d::{down_by_blows, tree_ledger};
use super::*;
use creeer_math::glam::DVec2;
use creeer_sim::trees::Part;

/// Crowns' piece ids (stems and bonded branches) and how many distinct physics
/// bodies they stand on.
fn crown_bodies(w: &ServerWorld) -> usize {
    let mut pieces: Vec<EntityId> = w.tree_parts();
    pieces.extend(w.solids.bonds.iter().map(|b| b.branch));
    let mut bodies: Vec<usize> = pieces.iter().filter_map(|id| w.index(*id)).collect();
    bodies.sort_unstable();
    bodies.dedup();
    bodies.len()
}

#[test]
fn a_loaded_crown_is_one_body_with_its_bonds() {
    let (mut w, ada, t, tree, east) = axehand();
    down_by_blows(&mut w, ada, &t, &tree, east);
    // This tree's bonds only (neighbours materialised about her are GS-9
    // rooted compounds whose untouched bonds dematerialise for the save).
    let stem0 = w.tree_parts()[0];
    let stump0 = w.rooted_of(t.id);
    let bonds_before = w
        .solids
        .bonds
        .iter()
        .filter(|b| b.stem == stem0 || Some(b.stem) == stump0)
        .count();
    assert!(bonds_before > 10, "the crown down bonded ({bonds_before})");
    assert_eq!(
        crown_bodies(&w),
        1,
        "a bonded crown is one compound body, not one body per branch"
    );
    let ledger_before = tree_ledger(&w, t.id);
    let stem = w.tree_parts()[0];
    let stem_mass = w.solids.bodies[&stem].mass();
    let stem_pith = w.solids.bodies[&stem].pith.clone();
    let branch = w
        .solids
        .bonds
        .iter()
        .find(|b| b.stem == stem0)
        .expect("a bonded branch of the crown")
        .branch;
    let branch_mass = w.solids.bodies[&branch].mass();
    let branch_pith = w.solids.bodies[&branch].pith.clone();

    let save = w.to_save();
    let mut back = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).unwrap(),
        super::tests::terrain(),
    );
    assert_eq!(back.solids.bonds.len(), bonds_before, "bonds after load");
    assert_eq!(crown_bodies(&back), 1, "the loaded crown is one body again");
    // Pieces survive the load: same wood mass, revision and pith axis (the
    // spec codec may reorder a cell's corners, as it does for every cut
    // solid — geometry and mass are the exact quantities).
    for (pid, mass, pith) in [
        (stem, stem_mass, &stem_pith),
        (branch, branch_mass, &branch_pith),
    ] {
        let loaded = &back.solids.bodies[&pid];
        assert!(
            (loaded.mass() - mass).abs() < 1e-12 * mass,
            "piece {pid:?} mass {} vs {mass}",
            loaded.mass()
        );
        assert_eq!(&loaded.pith, pith, "piece {pid:?} pith axis");
    }
    let ledger_after = tree_ledger(&back, t.id);
    assert!(
        (ledger_after - ledger_before).abs() < 1e-9 * ledger_before,
        "mass ledger across the load: {ledger_before} -> {ledger_after} kg"
    );
    // And it rests as one body: pieces that collide with former siblings would
    // fight and wander; a rebuilt compound stays where it was saved.
    let at_load = back.world.bodies[back.index(stem).expect("stem body")]
        .structure
        .position[0];
    wait(&mut back, ada, 300);
    let idx = back.index(stem).expect("stem body");
    let now = back.world.bodies[idx].structure.position[0];
    let vel = back.world.bodies[idx].structure.velocity[0];
    assert!(
        (now - at_load).length() < 2.5 && vel.is_finite(),
        "the loaded crown wandered {} m (vel {vel:?})",
        (now - at_load).length()
    );
}

#[test]
fn hinge_pivots_survive_a_save_round_trip() {
    let (mut w, _ada, t, tree, _east) = axehand();
    w.ensure_rooted(t.id).expect("the rooted tree");
    let pivot2 = tree.centreline_at(0.7).truncate();
    w.go_over(t.id, (&t, &tree), 0.7, Some((pivot2, DVec2::X)));
    let stem = w.tree_parts().into_iter().next().expect("the down stem");
    assert!(w.hinged_part(stem), "the stem hangs on its hinge");
    let pivot = w.trees.hinged_pivots[&stem];
    assert!(pivot.0.is_finite(), "the pivot is kept before the save");

    let save = w.to_save();
    let back = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).unwrap(),
        super::tests::terrain(),
    );
    assert!(back.hinged_part(stem), "still hinged after the load");
    assert_eq!(
        back.trees.hinged_pivots.get(&stem),
        Some(&pivot),
        "the hinge pivot (root-frame point and across axis) survives the save"
    );
    let idx = back.index(stem).expect("the stem a body");
    assert!(
        back.world
            .joints()
            .iter()
            .any(|j| j.a.0 == idx && j.b.is_none()),
        "the loaded world holds the hinge joint on the stem"
    );
}

#[test]
fn a_migrated_part_keeps_only_its_still_kept_branches() {
    let (mut w, _ada, t, tree, _east) = axehand();
    // A legacy part whose thinnest branch at every two-branch node was already
    // taken off in its day (`Part.cut`): migration must not resurrect them.
    let cut: Vec<u8> = tree
        .nodes
        .iter()
        .map(|n| u8::from(n.branches.len() >= 2))
        .collect();
    let part = Part {
        species: t.species,
        seed: t.seed,
        dbh: tree.dbh,
        from: 0.8,
        to: tree.height,
        cut,
    };
    let kept = tree.kept(&part);
    let in_span: usize = tree
        .nodes
        .iter()
        .filter(|n| n.z >= part.from && n.z < part.to)
        .map(|n| n.branches.len())
        .sum();
    assert!(
        kept.len() > 10 && kept.len() < in_span,
        "the part keeps {} of {} branches in its span",
        kept.len(),
        in_span
    );
    let forest = w.forest().expect("the packs have trees").clone();
    let species = &forest.species[usize::from(t.species)];
    let mut stem = tree.stem_solid(part.from, part.to, &species.wood);
    let stem_mass = stem.mass();
    let shift = stem.recenter();
    let turn = creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let body = super::solids::body_for_solid(
        &stem,
        t.base + turn * shift,
        turn,
        w.items.densities.as_ref(),
    )
    .expect("the part span is a body");
    let id = w.add_unlifted(body);
    w.trees.down.insert(t.id, part.from);
    w.migrate_saved_parts(vec![(id.0, part.clone())], vec![]);

    assert_eq!(
        w.solids.bonds.len(),
        kept.len(),
        "migration bonded every branch in the span, cut ones included"
    );
    let expected: f64 = stem_mass
        + kept
            .iter()
            .map(|&(k, b)| {
                let br = &tree.nodes[k].branches[b];
                br.wood + br.foliage
            })
            .sum::<f64>();
    let got: f64 = w.solids.bodies.values().map(|s| s.mass()).sum::<f64>()
        + w.solids.bonds.iter().map(|b| b.foliage_kg).sum::<f64>();
    assert!(
        (got - expected).abs() < 1e-9 * expected,
        "migrated mass {got} kg against kept-path {expected} kg (cut branches resurrected?)"
    );
    assert_eq!(
        crown_bodies(&w),
        1,
        "the migrated part is one compound body"
    );
}
