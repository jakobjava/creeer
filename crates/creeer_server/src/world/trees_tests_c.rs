//! Born-solid crowns (W3-7, split from `trees_tests` for the 400-line rule): a bond's
//! strength under load, and a crown cut piece by piece.

use super::trees_tests::{
    axehand, push_stem_down, put, stand, strike_until, tree_is_down, wait,
};
use super::trees_tests_b::{laid_mass, strike_at, surface_point, tree_ledger};
use super::*;
use creeer_net::message::Target;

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
    push_stem_down(&mut w, t.id, east);
    wait(&mut w, ada, 600);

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
    // A tree with a clear fall corridor to the east (no neighbour trunk within 3 m of
    // its fall line), so it lies flat instead of hanging in the stand: the subject is
    // cutting the down crown apart, not stagecraft around a hung-up tree.
    let (mut w, ada, t, tree, east) = {
        let mut w = super::tests::world();
        let ada = w.avatar_of("ada");
        super::tools_items_tests::steel_axe(&mut w, ada);
        let forest = std::sync::Arc::clone(w.forest().expect("the packs have trees"));
        let spawn = w.spawn();
        let (east0, _) = creeer_terrain::geology::deposits::tangent_frame(spawn.normalize());
        let mut pool: Vec<creeer_sim::trees::Standing> = forest
            .cells_near(spawn, 60.0)
            .into_iter()
            .flat_map(|c| forest.in_cell(&w.terrain, c))
            .collect();
        pool.sort_by(|a, b| {
            (a.base - spawn)
                .length()
                .total_cmp(&(b.base - spawn).length())
                .then(a.id.cmp(&b.id))
        });
        let pick = pool.iter().find(|cand| {
            if cand.species != 0 || !(0.20..0.28).contains(&cand.dbh) {
                return false;
            }
            let grown = forest.grow(cand);
            let mut s = 2.0;
            while s < grown.height {
                let p = cand.base + east0 * s;
                if pool.iter().any(|u| u.id != cand.id && (u.base - p).length() < 3.0) {
                    return false;
                }
                s += 2.0;
            }
            true
        });
        let t = *pick.expect("a spruce with a clear fall corridor");
        let tree = forest.grow(&t);
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
        (w, ada, t, tree, east)
    };
    let mut axe = w.carried(ada).expect("the axe in hand");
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
    if w
        .solids
        .stems
        .iter()
        .any(|(id, tid)| *tid == t.id && w.trees.hinged.contains(id))
    {
        push_stem_down(&mut w, t.id, east);
        wait(&mut w, ada, 600);
    }
    let before = tree_ledger(&w, t.id);
    let bonds_before = w.solids.bonds.len();
    assert!(bonds_before > 0, "the crown fell with its branches bonded");

    // Cut one branch off where it stands: the lowest reachable mid point (30–80% of
    // arc) of any bonded branch, re-aimed each blow from its current pose. Success is
    // the branch parting there: its original body is replaced by stub + outer piece
    // (the bond itself follows the stub, so the bond count need not drop).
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
            let arc: f64 = solid.pith.windows(2).map(|p| (p[1] - p[0]).length()).sum();
            let mut acc = 0.0;
            for p in solid.pith.windows(2) {
                acc += (p[1] - p[0]).length();
                let frac = acc / arc;
                if !(0.3..=0.8).contains(&frac) {
                    continue;
                }
                let world = s.position[0] + s.orientation[0] * p[1];
                let height = (world - w.ground_under(world)).dot(world.normalize());
                if best.as_ref().is_none_or(|(h, _, _)| height < *h) {
                    best = Some((height, bond.branch, p[1]));
                }
            }
        }
        let (_, id, local) = best.expect("a bonded branch lying low");
        (id, local)
    };
    let mut parted = false;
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
        if !w.solids.bonds.iter().any(|b| b.branch == branch_id) {
            parted = true;
            break;
        }
    }
    assert!(parted, "no branch parted in 160 blows at its mid point");

    // Then cut the stem itself in two at its mid span.
    let stems_of = |w: &ServerWorld| -> Vec<EntityId> {
        w.solids
            .stems
            .iter()
            .filter(|(_, tree_id)| **tree_id == t.id)
            .map(|(id, _)| *id)
            .collect()
    };
    // Strike the stem from where ada stands, at the stem point nearest her (at least
    // a metre from the butt end): teleporting her into the crown each blow knocks
    // the axe loose, so she only steps beside the stem when it is out of reach.
    let mut stem_accepted = 0usize;
    for blow in 0..200 {
        if stems_of(&w).len() >= 2 {
            break;
        }
        let Some(stem_id) = stems_of(&w).into_iter().next() else {
            break;
        };
        if w.carried(ada) != Some(axe)
            && let Some(item) = w.remove_item(axe)
        {
            // The crown tore the axe loose: take it up again.
            let _ = w.apply(&Command::Drop, Some(ada));
            w.put_in_hands(ada, item).ok();
            if let Some(now) = w.carried(ada) {
                axe = now;
            }
            wait(&mut w, ada, 30);
        }
        let solid = w.solids.bodies[&stem_id].clone();
        let (pos, turn) = {
            let s = &w.world.bodies[w.index(stem_id).unwrap()].structure;
            (s.position[0], s.orientation[0])
        };
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let butt_z = solid.pith.first().map_or(0.0, |p| p.z);
        let Some(mid) = solid
            .pith
            .iter()
            .filter(|p| p.z > butt_z + 1.0 && p.length() <= 6.0)
            .min_by(|a, b| {
                let da = (pos + turn * **a - me).length_squared();
                let db = (pos + turn * **b - me).length_squared();
                da.total_cmp(&db)
            })
            .copied()
        else {
            break;
        };
        let axis_point = pos + turn * mid;
        // Step towards the stem from outside the crown (teleporting beside it knocks
        // her down and tears the axe loose; stepping in from the edge does not).
        if (axis_point - me).length() > 2.3 {
            let toward = (axis_point - me)
                .reject_from(me.normalize())
                .normalize_or(DVec3::X);
            let feet = w.ground_under(me + toward * 1.2);
            put(&mut w, ada, feet);
            wait(&mut w, ada, 10);
            continue;
        }
        let outward = (me - axis_point)
            .reject_from(axis_point.normalize())
            .normalize_or(DVec3::X);
        let at = surface_point(&w, stem_id, axis_point, outward);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        if let Err(e) = w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(stem_id),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        ) {
            eprintln!(
                "STEMDBG rejected: {e} (dist {:.2}, ada-node {:.2})",
                (axis_point - me).length(),
                (me - pos).length()
            );
            continue;
        }
        stem_accepted += 1;
        wait(&mut w, ada, 120);
        if blow % 20 == 19 {
            println!(
                "STEMDBG blow {} accepted {} stem_mass {:.3} notes {:?}",
                blow + 1,
                stem_accepted,
                w.solids
                    .bodies
                    .get(&stem_id)
                    .map_or(-1.0, |s| s.mass()),
                w.take_notes()
            );
        }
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
