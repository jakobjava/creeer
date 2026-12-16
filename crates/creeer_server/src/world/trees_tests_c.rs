//! Born-solid crowns (W3-7, split from `trees_tests` for the 400-line rule): a crown
//! cut piece by piece (the bond-load test lives with GS-8's in `trees_tests_g`).

use super::trees_tests::{push_stem_down, stand, strike_until, tree_is_down, wait};
use super::trees_tests_d::{ledger_parts, print_ledger, retake_axe, stage_at, wait_for_rest};
use super::trees_tests_d::{surface_point, tree_ledger};
use super::*;
use creeer_net::message::Target;

#[test]
fn a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass() {
    // A tree with a clear fall corridor to the east (no neighbour trunk within 3 m of
    // its fall line), so it lies flat instead of hanging in the stand: the subject is
    // cutting the down crown apart, not stagecraft around a hung-up tree.
    let (mut w, ada, t, tree, east) = super::trees_tests_d::corridor_tree(true);
    let mut axe = w.carried(ada).expect("the axe in hand");
    let r = tree.radius(0.7);
    // Notch, then back cut (as in the branch test: a one-sided notch can hang in the
    // neighbours now that the crown collides).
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
    // Let the landed crown actually stop before cutting it (see `wait_for_rest`):
    // measured creeping at about 0.3 m/s here, rolling 33 m once struck.
    {
        let mut ids: Vec<EntityId> = w
            .solids
            .stems
            .iter()
            .filter(|(_, tree_id)| **tree_id == t.id)
            .map(|(id, _)| *id)
            .collect();
        ids.extend(w.solids.bonds.iter().map(|b| b.branch));
        wait_for_rest(&mut w, ada, &ids);
    }
    let before = tree_ledger(&w, t.id);
    let bonds_before = w.solids.bonds.len();
    assert!(bonds_before > 0, "the crown down with its branches bonded");

    // Cut one branch off where it stands: pick the lowest bonded branch mid
    // point (30-80% of arc) that has a clear standing side beside the intact
    // crown, re-aimed each blow from its current pose. Success is the branch
    // parting there: its original body is replaced by stub + outer piece.
    let mut candidates: Vec<(f64, EntityId, EntityId, DVec3, f64)> = Vec::new();
    let falling = super::trees_tests::falling_stem(&w, t.id);
    for bond in w.solids.bonds.iter().filter(|b| b.stem == falling) {
        let Some(solid) = w.solids.bodies.get(&bond.branch) else {
            continue;
        };
        let Some((pos, turn)) = w.piece_world_pose(bond.branch) else {
            continue;
        };
        let arc: f64 = solid.pith.windows(2).map(|p| (p[1] - p[0]).length()).sum();
        let (mut best_h, mut best_p, mut best_frac, mut acc) = (f64::INFINITY, None, 0.0, 0.0);
        for p in solid.pith.windows(2) {
            acc += (p[1] - p[0]).length();
            let frac = acc / arc;
            if !(0.3..=0.8).contains(&frac) {
                continue;
            }
            let world = pos + turn * p[1];
            let height = (world - w.ground_under(world)).dot(world.normalize());
            if height < best_h {
                best_h = height;
                best_p = Some(p[1]);
                best_frac = frac;
            }
        }
        if let Some(local) = best_p {
            candidates.push((best_h, bond.branch, bond.stem, local, best_frac));
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    print_ledger("before branch blows", &w, t.id);
    let (branch_id, branch_root, at_local, outward, aim_frac) = candidates
        .into_iter()
        .find_map(|(_, id, root, local, frac)| {
            let (pos, turn) = w.piece_world_pose(id)?;
            let axis_point = pos + turn * local;
            let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
            let prefer = (me - axis_point)
                .reject_from(axis_point.normalize())
                .normalize_or(DVec3::X);
            let dir = super::trees_tests_d::try_stage_at(&mut w, ada, &mut axe, id, local, prefer)?;
            Some((id, root, local, dir, frac))
        })
        .expect("a bonded branch with an unobstructed standing side");
    let _ = at_local;
    let branch_keys_before: std::collections::BTreeSet<EntityId> =
        w.solids.bodies.keys().copied().collect();
    let orig_branch_mass = w.solids.bodies[&branch_id].mass();
    let mut parted = false;
    for blow in 0..160 {
        axe = retake_axe(&mut w, ada, axe);
        let Some((pos, turn)) = w.piece_world_pose(branch_id) else {
            break;
        };
        // Re-aim from the stub's current pith at the same arc fraction: a
        // bite recentres the piece, so the picked local point goes stale
        // (and past the stub's tip once it parts near there).
        let at_local = {
            let solid = &w.solids.bodies[&branch_id];
            let arc: f64 = solid.pith.windows(2).map(|p| (p[1] - p[0]).length()).sum();
            let mut left = aim_frac * arc;
            let mut point = solid.pith[0];
            for p in solid.pith.windows(2) {
                let seg = (p[1] - p[0]).length();
                if left <= seg {
                    point = p[0].lerp(p[1], left / seg.max(1e-12));
                    break;
                }
                left -= seg;
            }
            point
        };
        let axis_point = pos + turn * at_local;
        let at = surface_point(&w, branch_id, axis_point, outward);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let res = w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(branch_root),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        );
        if res.is_err() {
            wait(&mut w, ada, 30);
            continue;
        }
        wait(&mut w, ada, 120);
        let notes = w.take_notes();
        let drift = ledger_parts(&w, t.id).iter().sum::<f64>() - before;
        if drift.abs() > 1e-6 * before {
            print_ledger(&format!("branch blow {} DRIFT", blow + 1), &w, t.id);
            eprintln!("CUTDBG branch notes {notes:?}");
        }
        // Parted where aimed: the stub has lost the outer wood and a new
        // solid (the outer piece) exists. The stub keeps the branch's solid
        // id and its bond; the ledger assert below closes over the whole
        // tree regardless of what else the landing shed.
        let stub_mass = w.solids.bodies.get(&branch_id).map_or(0.0, |s| s.mass());
        // Parted detection (staging only): the stub lost wood, a new solid
        // exists, and either the loss is large or the blow itself told the
        // pieces lie apart. (A sever near the tip leaves ~85% of the mass
        // in the stub — measured 85.5% on the GS-9 born stem, GS-9 probe.)
        if stub_mass < orig_branch_mass
            && w.solids
                .bodies
                .keys()
                .any(|id| !branch_keys_before.contains(id))
            && (stub_mass < 0.85 * orig_branch_mass
                || notes.iter().any(|(_, n)| n.contains("pieces lie apart")))
        {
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
    // The branch cut may have shifted the assembly: let it stop again, then
    // stage her ONCE for the stem (see `stage_at`).
    {
        let mut ids = stems_of(&w);
        ids.extend(w.solids.bonds.iter().map(|b| b.branch));
        wait_for_rest(&mut w, ada, &ids);
    }
    let stem_id = stems_of(&w).into_iter().next().expect("the stem a solid");
    // The lowest mid point (1 m from either end of the pith arc): where she
    // can stand at ground level beside it, as for the branch above.
    let mid = {
        let solid = w.solids.bodies[&stem_id].clone();
        let (pos, turn) = w.piece_world_pose(stem_id).expect("the stem a piece");
        let arc: f64 = solid.pith.windows(2).map(|p| (p[1] - p[0]).length()).sum();
        let (mut best, mut acc) = (f64::INFINITY, 0.0);
        let mut point = solid.pith[0];
        for p in solid.pith.windows(2) {
            acc += (p[1] - p[0]).length();
            if !(1.0..arc - 1.0).contains(&acc) {
                continue;
            }
            let world = pos + turn * p[1];
            let height = (world - w.ground_under(world)).dot(world.normalize());
            if height < best {
                best = height;
                point = p[1];
            }
        }
        point
    };
    // Prefer the downhill side: blows struck from there drive the stem uphill,
    // against the slope it would roll down (measured rolling 33 m from the
    // other side). `stage_at` still tries every side until one stands.
    let stem_outward = {
        let (pos, turn) = w.piece_world_pose(stem_id).expect("the stem a piece");
        let axis_point = pos + turn * mid;
        let up = axis_point.normalize();
        let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let h = |d: DVec3| w.ground_under(axis_point + d * 2.0).dot(up);
        let grad = east * (h(east) - h(-east)) + north * (h(north) - h(-north));
        (-grad).reject_from(up).normalize_or(DVec3::X)
    };
    let stem_outward = stage_at(&mut w, ada, &mut axe, stem_id, mid, stem_outward);
    // GS-3 staging: haft across the stem's grain (the pose the deleted
    // flag's across-grain edge played from), held through every blow.
    let stem_grain = super::tools_items_tests3::grain_world(&w, stem_id);
    let stem_up = w.world.bodies[w.index(ada).unwrap()].structure.position[0].normalize();
    let stem_turn =
        super::tools_items_tests3::steer_haft_along(&mut w, ada, stem_grain.cross(stem_up));
    for blow in 0..200 {
        if stems_of(&w).len() >= 2 {
            break;
        }
        axe = retake_axe(&mut w, ada, axe);
        let Some((pos, turn)) = w.piece_world_pose(stem_id) else {
            break;
        };
        let axis_point = pos + turn * mid;
        let at = surface_point(&w, stem_id, axis_point, stem_outward);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        super::tools_items_tests3::steer_held_turn(&mut w, ada, stem_turn, 30);
        let res = w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(stem_id),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        );
        if res.is_err() {
            super::tools_items_tests3::steer_held_turn(&mut w, ada, stem_turn, 30);
            continue;
        }
        super::tools_items_tests3::steer_held_turn(&mut w, ada, stem_turn, 120);
        let notes = w.take_notes();
        let drift = ledger_parts(&w, t.id).iter().sum::<f64>() - before;
        if drift.abs() > 1e-6 * before {
            print_ledger(&format!("stem blow {} DRIFT", blow + 1), &w, t.id);
            eprintln!("CUTDBG stem notes {notes:?}");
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
