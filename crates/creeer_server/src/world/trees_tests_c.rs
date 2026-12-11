//! Born-solid crowns (W3-7, split from `trees_tests` for the 400-line rule): a bond's
//! strength under load, and a crown cut piece by piece.

use super::trees_tests::{axehand, stand, strike_until, tree_is_down, wait};
use super::trees_tests_b::{laid_mass, strike_at, surface_point, tree_ledger};
use super::*;

#[test]
fn a_branch_bond_holds_under_load_and_severs_above_its_strength() {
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

    let bond = w.solids.bonds.first().expect("a bonded branch").clone();
    assert!(
        bond.break_stress.is_finite(),
        "spruce law gives a break stress"
    );
    let branch_idx = w.index(bond.branch).expect("the branch a body");
    let weight = w.world.bodies[branch_idx].structure.total_mass() * 9.81;
    let laid_before = laid_mass(&w);
    // Twice the branch's own weight hanging on it: the junction stress stays well
    // under its bending strength, and the bond holds.
    {
        let s = &mut w.world.bodies[branch_idx].structure;
        let up = s.position[0].normalize();
        s.load[0] = -up * (2.0 * weight);
        w.world.bodies[branch_idx].wake();
    }
    wait(&mut w, ada, 120);
    assert!(
        w.solids.bonds.iter().any(|b| b.branch == bond.branch),
        "the bond severed under twice its branch's weight"
    );
    // An overload no junction carries: sustained, it tears in half a second of ticks,
    // laying the branch's foliage where it hangs.
    {
        let s = &mut w.world.bodies[branch_idx].structure;
        let up = s.position[0].normalize();
        s.load[0] = -up * (200.0 * weight);
    }
    for _ in 0..20 {
        wait(&mut w, ada, 30);
        if !w.solids.bonds.iter().any(|b| b.branch == bond.branch) {
            break;
        }
    }
    assert!(
        !w.solids.bonds.iter().any(|b| b.branch == bond.branch),
        "the bond held under a 200x overload"
    );
    let laid_kg = laid_mass(&w) - laid_before;
    assert!(
        (laid_kg - bond.foliage_kg).abs() < 1e-9 * bond.foliage_kg.max(1.0),
        "foliage laid on severance {laid_kg} kg vs the bond's {} kg",
        bond.foliage_kg
    );
}

#[test]
fn a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass() {
    let (mut w, ada, t, tree, east) = axehand();
    let axe = w.carried(ada).expect("the axe in hand");
    let r = tree.radius(0.7);
    // Notch, then back cut (as in the branch test: a one-sided notch can hang in the
    // neighbours now that the crown collides).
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
    let before = tree_ledger(&w, t.id);
    let bonds_before = w.solids.bonds.len();
    assert!(bonds_before > 0, "the crown fell with its branches bonded");

    // Cut one branch off where it stands: the lowest reachable mid point of any
    // bonded branch, re-aimed each blow from its current pose.
    let (branch_id, at_local) = {
        let mut best: Option<(f64, EntityId, DVec3)> = None;
        for bond in &w.solids.bonds {
            let Some(solid) = w.solids.bodies.get(&bond.branch) else {
                continue;
            };
            let Some(i) = w.index(bond.branch) else {
                continue;
            };
            let s = &w.world.bodies[i].structure;
            for &p in &solid.pith {
                let world = s.position[0] + s.orientation[0] * p;
                let height = (world - w.ground_under(world)).dot(world.normalize());
                if best.as_ref().is_none_or(|(h, _, _)| height < *h) {
                    best = Some((height, bond.branch, p));
                }
            }
        }
        let (_, id, local) = best.expect("a bonded branch lying low");
        (id, local)
    };
    for _ in 0..160 {
        let Some(i) = w.index(branch_id) else { break };
        let (pos, turn) = {
            let s = &w.world.bodies[i].structure;
            (s.position[0], s.orientation[0])
        };
        let axis_point = pos + turn * at_local;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let outward = (me - axis_point)
            .reject_from(axis_point.normalize())
            .normalize_or(DVec3::X);
        let at = surface_point(&w, branch_id, axis_point, outward);
        if !strike_at(&mut w, ada, axe, branch_id, at, 0.9) {
            continue;
        }
        wait(&mut w, ada, 120);
        if w.solids.bonds.len() < bonds_before {
            break;
        }
    }
    assert!(
        w.solids.bonds.len() < bonds_before,
        "no branch came off in 160 blows at its mid point"
    );

    // Then cut the stem itself in two at its mid span.
    let stems_of = |w: &ServerWorld| -> Vec<EntityId> {
        w.solids
            .stems
            .iter()
            .filter(|(_, tree_id)| **tree_id == t.id)
            .map(|(id, _)| *id)
            .collect()
    };
    for _blow in 0..200 {
        if stems_of(&w).len() >= 2 {
            break;
        }
        let Some(stem_id) = stems_of(&w).into_iter().next() else {
            break;
        };
        let solid = w.solids.bodies[&stem_id].clone();
        let mid = solid.pith[solid.pith.len() / 2];
        let (pos, turn) = {
            let s = &w.world.bodies[w.index(stem_id).unwrap()].structure;
            (s.position[0], s.orientation[0])
        };
        let axis_point = pos + turn * mid;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let outward = (me - axis_point)
            .reject_from(axis_point.normalize())
            .normalize_or(DVec3::X);
        let at = surface_point(&w, stem_id, axis_point, outward);
        if !strike_at(&mut w, ada, axe, stem_id, at, 1.6) {
            continue;
        }
        wait(&mut w, ada, 120);
    }
    assert!(
        stems_of(&w).len() >= 2,
        "the stem never came in two: {} stem pieces",
        stems_of(&w).len()
    );
    let after = tree_ledger(&w, t.id);
    assert!(
        (after - before).abs() < 1e-9 * before,
        "mass ledger piece by piece: {before} -> {after} kg"
    );
}
