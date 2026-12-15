//! Born-compound crown landing and sever incline (GS-8): a down crowned stem
//! rests on its own branch pieces, and the fall's sever incline is the notch
//! opening the played cells carry.

use super::solids::notch_opening_from_cells;
use super::trees_tests::{axehand, push_stem_down, stand, strike_until, tree_is_down, wait};
use super::trees_tests_d::wait_for_rest;
use super::*;

#[test]
fn the_sever_incline_is_the_notch_opening_the_cells_carry() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    // The notch side in the tree frame (the fall way the section will name):
    // world east back through the leaned frame, flattened to horizontal.
    let species = &w.forest().unwrap().species[usize::from(t.species)];
    let leaned =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let side = leaned.conjugate() * east;
    let toward = DVec3::new(side.x, side.y, 0.0).normalize_or(DVec3::X);
    let solid = w.solids.standing.get(&t.id).expect("the played solid");
    let opening = notch_opening_from_cells(solid, &tree, 0.7, toward);
    // First principles: a wedge groove's walls stand at the edge's half-angle
    // (steel axe ~22.5° in the packs) from vertical, so the groove's opening —
    // the angle it closes through — is twice the measured tilt (~45° here,
    // pinned with a wide band: the assert is that the cells carry a real
    // opening near the groove geometry, not that a constant was read).
    println!("NOTCH opening from cells {opening:.4} rad");
    assert!(
        (0.6..1.0).contains(&opening),
        "opening from the cells {opening} rad, expected near the groove's ~0.79 rad"
    );
}

#[test]
fn a_crowned_stem_lands_on_its_branches() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);
    wait(&mut w, ada, 900);
    if w.solids
        .stems
        .iter()
        .any(|(id, tid)| *tid == t.id && w.trees.hinged.contains(id))
    {
        push_stem_down(&mut w, t.id, east);
        wait(&mut w, ada, 600);
    }
    let stem_id = *w
        .solids
        .stems
        .iter()
        .find(|(_, tid)| **tid == t.id)
        .map(|(id, _)| id)
        .expect("the down stem");
    let mut ids: Vec<EntityId> = vec![stem_id];
    ids.extend(w.solids.bonds.iter().map(|b| b.branch));
    assert!(
        w.solids.bonds.iter().any(|b| b.stem == stem_id),
        "the crown down with branches bonded"
    );
    wait_for_rest(&mut w, ada, &ids);
    assert!(
        !w.trees.hinged.contains(&stem_id),
        "the hinge still held after the crown came to rest"
    );
    // No vertex of any piece of the compound (stem or bonded branch) below
    // the ground surface by more than 0.02 m: the crown rests on its own
    // branch hulls, which ride the one compound body (row 14).
    let mut worst = f64::INFINITY;
    let mut pieces: Vec<EntityId> = vec![stem_id];
    pieces.extend(
        w.solids
            .bonds
            .iter()
            .filter(|b| b.stem == stem_id)
            .map(|b| b.branch),
    );
    for pid in pieces {
        let (pos, turn) = w.piece_world_pose(pid).expect("piece pose");
        for cell in w.solids.bodies[&pid].cells().iter() {
            for v in &cell.vertices {
                let world = pos + turn * *v;
                let h = (world - w.ground_under(world)).dot(world.normalize());
                worst = worst.min(h);
            }
        }
    }
    println!("CROWN worst clearance {worst:.4} m");
    assert!(
        worst >= -0.02,
        "a hull vertex sits {worst:.3} m below ground after rest"
    );
}
