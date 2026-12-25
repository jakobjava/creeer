//! Born-compound crown landing and sever incline (GS-8): a down crowned stem
//! rests on its own branch pieces, and the fall's sever incline is the notch
//! opening the played cells carry.

use super::solids::notch_opening_from_cells;
use super::trees_tests::{axehand, push_stem_down, stand, strike_until, tree_is_down, wait};
use super::trees_tests_d::{laid_mass, wait_for_rest};
use super::*;

#[test]
fn the_sever_incline_is_the_notch_opening_the_cells_carry() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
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
    let solid = w
        .solids
        .bodies
        .get(&w.rooted_of(t.id).expect("rooted"))
        .expect("the played solid");
    let opening = notch_opening_from_cells(solid, &tree, 0.7, toward, DVec3::ZERO);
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
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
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
    let stem_id = super::trees_tests::falling_stem(&w, t.id);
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
#[test]
fn a_branch_bond_holds_under_load_and_severs_above_its_strength() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);
    wait(&mut w, ada, 900);
    push_stem_down(&mut w, t.id, east);
    wait(&mut w, ada, 600);

    // Stage the bonded branch whose junction reaches twice break stress under
    // the gentlest total load (GS-8 birth-order change: record order made
    // `bonds.first()` a branch needing 170 kN ≈ 31 g, whose speed in the
    // 30-tick sustained window lets crown drag cancel the load before the
    // count completes; the old first bond needed 85 kN ≈ 15 g and severed).
    // Staging only: the 0.3x-holds / 2x-severs / ledger assertions below are
    // unchanged, and the force maths is the test's own, per bond.
    let bond = {
        // The falling compound's bonds (the stump keeps its rooted root's
        // bonds below the cut, GS-9; severance pricing skips rooted roots).
        let first_stem = w
            .solids
            .bonds
            .iter()
            .find(|b| b.stem == super::trees_tests::falling_stem(&w, t.id))
            .expect("a bonded branch")
            .stem;
        let total0 = w.world.bodies[w.index(first_stem).expect("root")]
            .structure
            .total_mass();
        let force2 = |w: &ServerWorld, b: &super::solids::NodeBond| -> f64 {
            let m_branch = w.solids.bodies[&b.branch].mass() + b.foliage_kg;
            let (ro, rt) = w.root_world_pose(b.stem).expect("root pose");
            let base = ro + rt * b.stem_local;
            let (po, pt) = w.piece_world_pose(b.branch).expect("branch pose");
            let cen = w.solids.bodies[&b.branch].mass_properties().1;
            let com = po + pt * cen;
            let lever = (com - base).reject_from(com.normalize()).length();
            let area = std::f64::consts::PI * b.base_radius * b.base_radius;
            let section = area * b.base_radius / 4.0;
            2.0 * b.break_stress * total0 / (m_branch * (1.0 / area + lever / section))
        };
        let falling_root = super::trees_tests::falling_stem(&w, t.id);
        w.solids
            .bonds
            .iter()
            .filter(|b| b.stem == falling_root)
            .map(|b| (force2(&w, b), b.clone()))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .expect("a bonded branch")
            .1
    };
    let root_idx = w.index(bond.stem).expect("the crown a body");
    // The load a weight hung on the branch puts on its junction, staged as a
    // downward force at the compound's centre with the crown airborne: a
    // bonded branch has no body of its own to load, and severance judges the
    // bond by the acceleration the load produces (a − g = load/total, the
    // branch's share m_branch·(a − g) is the bond force). The force for a
    // target junction stress comes from the bond's own section
    // (σ = F·(1/A + lever/W), A = πr², W = πr³/4) and break stress; the
    // branch's own weight (a few MPa at this section) is far below both
    // targets. Airborne, so the ground cannot soak the load up.
    let branch_wood = w.solids.bodies[&bond.branch].mass();
    let m_branch = branch_wood + bond.foliage_kg;
    let total = w.world.bodies[root_idx].structure.total_mass();
    let (root_origin, root_turn) = w.root_world_pose(bond.stem).expect("root pose");
    let base = root_origin + root_turn * bond.stem_local;
    let (piece_origin, piece_turn) = w.piece_world_pose(bond.branch).expect("branch pose");
    let cen = w.solids.bodies[&bond.branch].mass_properties().1;
    let com = piece_origin + piece_turn * cen;
    let up = com.normalize();
    let lever = (com - base).reject_from(up).length();
    let r_base = bond.base_radius;
    let area = std::f64::consts::PI * r_base * r_base;
    let section = area * r_base / 4.0;
    let force_for = |target: f64| target * total / (m_branch * (1.0 / area + lever / section));
    {
        let body = &mut w.world.bodies[root_idx];
        // High enough that even a thick intact base branch stays airborne
        // through the 0.3x hold + 2.0x break-stress acceleration phases.
        body.structure.position[0] += up * 2000.0;
        body.structure.velocity[0] = DVec3::ZERO;
        body.structure.angular_velocity[0] = DVec3::ZERO;
        body.solver.reset_history(&body.structure);
        body.sleep.asleep = false;
    }
    w.solids
        .prev_motion
        .insert(bond.stem, (DVec3::ZERO, DVec3::ZERO));
    let laid_before = laid_mass(&w);
    // Hang `force` at the centre for `ticks` (re-applied each tick: a
    // severance rebuild replaces the body and its load with it).
    let hang = |w: &mut ServerWorld, force: f64, ticks: u64| {
        for _ in 0..ticks {
            if let Some(i) = w.index(bond.stem) {
                w.world.bodies[i].structure.load[0] = -up * force;
            }
            wait(w, ada, 1);
        }
    };
    // A third of break stress in the junction: the bond holds.
    hang(&mut w, force_for(0.3 * bond.break_stress), 120);
    assert!(
        w.solids.bonds.iter().any(|b| b.branch == bond.branch),
        "the bond severed under a third of its break stress"
    );
    // Twice break stress (sustained, in half a second of ticks it tears),
    // laying the branch's foliage where it hangs. Re-staged airborne from
    // rest before EVERY round (GS-9): drag decay across rounds otherwise
    // drops the junction stress below break before the 30-tick sustained
    // window completes (measured peak over-ticks 28/30, GS-9 probe).
    let bonds_before: Vec<(EntityId, EntityId, f64)> = (w.solids.bonds.iter())
        .map(|b| (b.stem, b.branch, b.foliage_kg))
        .collect();
    let standing_before: Vec<(u64, EntityId)> =
        w.trees.rooted.iter().map(|(t, r)| (*t, *r)).collect();
    for _round in 0..20 {
        if let Some(i) = w.index(bond.stem) {
            let body = &mut w.world.bodies[i];
            body.structure.position[0] += up * 2000.0;
            body.structure.velocity[0] = DVec3::ZERO;
            body.structure.angular_velocity[0] = DVec3::ZERO;
            body.solver.reset_history(&body.structure);
            body.sleep.asleep = false;
        }
        w.solids
            .prev_motion
            .insert(bond.stem, (DVec3::ZERO, DVec3::ZERO));
        hang(&mut w, force_for(2.0 * bond.break_stress), 30);
        if !w.solids.bonds.iter().any(|b| b.branch == bond.branch) {
            break;
        }
    }
    assert!(
        !w.solids.bonds.iter().any(|b| b.branch == bond.branch),
        "the bond held under twice its break stress"
    );
    let laid_kg = laid_mass(&w) - laid_before;
    // The 200x load tears through the stem: a neighbour bond may go with the
    // target. The ledger must close: every severed bond lays exactly its foliage.
    // (The crown gone from beside them, untouched trees that stand there go back to the forest's
    // record, foliage and all: `dematerialise_tree`. Those alone, whole and not down, tore no bond.)
    let to_forest = |stem: &EntityId| {
        (standing_before.iter()).any(|(tree, root)| {
            root == stem
                && !w.trees.rooted.contains_key(tree)
                && !w.trees.down.contains_key(tree)
                && !w.solids.bodies.contains_key(root)
        })
    };
    let severed_kg: f64 = bonds_before
        .iter()
        .filter(|(_, branch, _)| !w.solids.bonds.iter().any(|b| b.branch == *branch))
        .filter(|(stem, ..)| !to_forest(stem))
        .map(|(.., kg)| *kg)
        .sum();
    assert!(
        (laid_kg - severed_kg).abs() < 1e-9 * severed_kg.max(1.0),
        "foliage laid on severance {laid_kg} kg vs severed bonds {severed_kg} kg \
         (target bond {})",
        bond.foliage_kg
    );
}
