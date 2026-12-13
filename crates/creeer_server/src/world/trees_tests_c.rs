//! Born-solid crowns (W3-7, split from `trees_tests` for the 400-line rule): a bond's
//! strength under load, and a crown cut piece by piece.

use super::trees_tests::{axehand, push_stem_down, stand, strike_until, tree_is_down, wait};
use super::trees_tests_b::{laid_mass, surface_point, tree_ledger};
use super::trees_tests_d::{
    hands_dist, ledger_parts, print_ledger, retake_axe, stage_at, wait_for_rest,
};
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
        body.structure.position[0] += up * 150.0;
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
    // laying the branch's foliage where it hangs.
    let bonds_before: Vec<(EntityId, f64)> = w
        .solids
        .bonds
        .iter()
        .map(|b| (b.branch, b.foliage_kg))
        .collect();
    for _ in 0..20 {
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
    let severed_kg: f64 = bonds_before
        .iter()
        .filter(|(branch, _)| !w.solids.bonds.iter().any(|b| b.branch == *branch))
        .map(|(_, kg)| *kg)
        .sum();
    assert!(
        (laid_kg - severed_kg).abs() < 1e-9 * severed_kg.max(1.0),
        "foliage laid on severance {laid_kg} kg vs severed bonds {severed_kg} kg \
         (target bond {})",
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
            // Flat-ish ground along the fall line too: on a slope the landed
            // bonded crown creeps and rolls for tens of metres when struck
            // (measured), so no fixed staging can cut it — the subject here is
            // cutting a down crown apart, not chasing a rolling one.
            let (mut lo, mut hi, mut s) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
            while s < grown.height {
                let p = cand.base + east0 * s;
                if s >= 2.0
                    && pool
                        .iter()
                        .any(|u| u.id != cand.id && (u.base - p).length() < 3.0)
                {
                    return false;
                }
                let h = w.ground_under(p).dot(p.normalize());
                lo = lo.min(h);
                hi = hi.max(h);
                s += 2.0;
            }
            hi - lo < 1.5
        });
        let t = *pick.expect("a spruce with a clear, flat fall corridor");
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
    assert!(bonds_before > 0, "the crown fell with its branches bonded");

    // Cut one branch off where it stands: the lowest reachable mid point (30–80% of
    // arc) of any bonded branch, re-aimed each blow from its current pose. Success is
    // the branch parting there: its original body is replaced by stub + outer piece
    // (the bond itself follows the stub, so the bond count need not drop).
    let (branch_id, branch_root, at_local) = {
        let mut best: Option<(f64, EntityId, EntityId, DVec3)> = None;
        for bond in &w.solids.bonds {
            let Some(solid) = w.solids.bodies.get(&bond.branch) else {
                continue;
            };
            let Some((pos, turn)) = w.piece_world_pose(bond.branch) else {
                continue;
            };
            let arc: f64 = solid.pith.windows(2).map(|p| (p[1] - p[0]).length()).sum();
            let mut acc = 0.0;
            for p in solid.pith.windows(2) {
                acc += (p[1] - p[0]).length();
                let frac = acc / arc;
                if !(0.3..=0.8).contains(&frac) {
                    continue;
                }
                let world = pos + turn * p[1];
                let height = (world - w.ground_under(world)).dot(world.normalize());
                if best.as_ref().is_none_or(|(h, _, _, _)| height < *h) {
                    best = Some((height, bond.branch, bond.stem, p[1]));
                }
            }
        }
        let (_, id, root, local) = best.expect("a bonded branch lying low");
        (id, root, local)
    };
    let branch_keys_before: std::collections::BTreeSet<EntityId> =
        w.solids.bodies.keys().copied().collect();
    let orig_branch_mass = w.solids.bodies[&branch_id].mass();
    print_ledger("before branch blows", &w, t.id);
    // Stage her ONCE for this target (see `stage_at`): fixed side, 1.0 m out
    // from the aimed surface point, never re-derived from her body per blow.
    let outward = {
        let (pos, turn) = w.piece_world_pose(branch_id).expect("the branch a piece");
        let axis_point = pos + turn * at_local;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        (me - axis_point)
            .reject_from(axis_point.normalize())
            .normalize_or(DVec3::X)
    };
    let outward = stage_at(&mut w, ada, &mut axe, branch_id, at_local, outward);
    let mut parted = false;
    for blow in 0..160 {
        axe = retake_axe(&mut w, ada, axe);
        let Some((pos, turn)) = w.piece_world_pose(branch_id) else {
            break;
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
        let verdict = match &res {
            Ok(()) => "accepted".to_owned(),
            Err(e) => format!("REJECTED {e}"),
        };
        eprintln!(
            "CUTDBG branch blow {} hands {:.3} {verdict}",
            blow + 1,
            hands_dist(&w, ada, at)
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
        if stub_mass < 0.85 * orig_branch_mass
            && w.solids
                .bodies
                .keys()
                .any(|id| !branch_keys_before.contains(id))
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
    for blow in 0..200 {
        if stems_of(&w).len() >= 2 {
            break;
        }
        axe = retake_axe(&mut w, ada, axe);
        let Some((pos, turn)) = w.piece_world_pose(stem_id) else {
            break;
        };
        let i = w.index(stem_id).expect("the stem a body");
        let axis_point = pos + turn * mid;
        let at = surface_point(&w, stem_id, axis_point, stem_outward);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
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
        let verdict = match &res {
            Ok(()) => "accepted".to_owned(),
            Err(e) => format!("REJECTED {e}"),
        };
        eprintln!(
            "CUTDBG stem blow {} hands {:.3} {verdict} ada {:?} stemorg {:?}",
            blow + 1,
            hands_dist(&w, ada, at),
            w.world.bodies[w.index(ada).unwrap()].structure.position[0],
            w.world.bodies[i].structure.position[0]
        );
        if res.is_err() {
            wait(&mut w, ada, 30);
            continue;
        }
        wait(&mut w, ada, 120);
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
