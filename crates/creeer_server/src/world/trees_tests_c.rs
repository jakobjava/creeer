//! Born-solid crowns (W3-7, split from `trees_tests` for the 400-line rule): a bond's
//! strength under load, and a crown cut piece by piece.

use super::trees_tests::{
    axehand, push_stem_down, put, stand, strike_until, tree_is_down, wait,
};
use super::trees_tests_b::{laid_mass, surface_point, tree_ledger};
use super::*;
use creeer_net::message::Target;

/// Hand-to-target distance (m) as the reach law measures it (hands from her centre).
fn hands_dist(w: &ServerWorld, ada: EntityId, at: DVec3) -> f64 {
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    (at - creeer_sim::reach::hands(centre, centre.normalize())).length()
}

/// The ledger's parts (stump, solid bodies, bond foliage, laid loose), kg.
fn ledger_parts(w: &ServerWorld, tree_id: u64) -> [f64; 4] {
    [
        w.solids.standing.get(&tree_id).map_or(0.0, |s| s.mass()),
        w.solids.bodies.values().map(|s| s.mass()).sum(),
        w.solids.bonds.iter().map(|b| b.foliage_kg).sum(),
        w.items.laid.values().map(|(item, ..)| item.mass()).sum(),
    ]
}

fn print_ledger(tag: &str, w: &ServerWorld, tree_id: u64) {
    let p = ledger_parts(w, tree_id);
    eprintln!(
        "LEDGERDBG {tag}: stump {:.6} bodies {:.6} foliage {:.6} laid {:.6} total {:.6}",
        p[0],
        p[1],
        p[2],
        p[3],
        p.iter().sum::<f64>()
    );
}

/// Stages ada ONCE for a target at `at_local` on `id`: a fixed horizontal side
/// (tried in order of closeness to `prefer`), 1.0 m out from the aimed surface
/// point, keeping the first side where she stands still, upright and in reach
/// after settling — a side under the crown or down a steep face ejects or
/// slides her (measured: 45 m in 200 blows when the side was blind).
fn stage_at(
    w: &mut ServerWorld,
    ada: EntityId,
    axe: &mut EntityId,
    id: EntityId,
    at_local: DVec3,
    prefer: DVec3,
) -> DVec3 {
    let pose = |w: &ServerWorld| {
        let s = &w.world.bodies[w.index(id).expect("target a body")].structure;
        (s.position[0], s.orientation[0])
    };
    let (pos, turn) = pose(w);
    let axis0 = pos + turn * at_local;
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(axis0.normalize());
    let mut dirs: Vec<DVec3> = (0..8)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            (east * a.cos() + north * a.sin())
                .reject_from(axis0.normalize())
                .normalize_or(east)
        })
        .collect();
    dirs.sort_by(|a, b| b.dot(prefer).total_cmp(&a.dot(prefer)));
    for dir in dirs {
        let (pos, turn) = pose(w);
        let at = surface_point(w, id, pos + turn * at_local, dir);
        let feet = w.ground_under(at + dir * 1.0);
        put(w, ada, feet);
        wait(w, ada, 25);
        *axe = retake_axe(w, ada, *axe);
        let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let drift = (centre - feet).reject_from(feet.normalize()).length();
        let d = hands_dist(w, ada, at);
        let fallen = w.person(ada).is_some_and(|p| p.fallen());
        eprintln!(
            "CUTDBG stage id {id:?} hands {d:.2} drift {drift:.2} fallen {fallen}"
        );
        if drift < 0.6 && !fallen && d < 2.2 {
            return dir;
        }
    }
    panic!("no side to stand at for {id:?} (every side ejected her or was out of reach)");
}

/// Takes the axe up again if a blow tore it loose (she does not move).
fn retake_axe(w: &mut ServerWorld, ada: EntityId, axe: EntityId) -> EntityId {
    if w.carried(ada) != Some(axe)
        && let Some(item) = w.remove_item(axe)
    {
        let _ = w.apply(&Command::Drop, Some(ada));
        w.put_in_hands(ada, item).ok();
        if let Some(now) = w.carried(ada) {
            wait(w, ada, 30);
            return now;
        }
    }
    axe
}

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
    print_ledger("before branch blows", &w, t.id);
    // Stage her ONCE for this target (see `stage_at`): fixed side, 1.0 m out
    // from the aimed surface point, never re-derived from her body per blow.
    let outward = {
        let i = w.index(branch_id).expect("the branch a body");
        let s = &w.world.bodies[i].structure;
        let axis_point = s.position[0] + s.orientation[0] * at_local;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        (me - axis_point)
            .reject_from(axis_point.normalize())
            .normalize_or(DVec3::X)
    };
    let outward = stage_at(&mut w, ada, &mut axe, branch_id, at_local, outward);
    let mut parted = false;
    for blow in 0..160 {
        axe = retake_axe(&mut w, ada, axe);
        let Some(i) = w.index(branch_id) else { break };
        let (pos, turn) = {
            let s = &w.world.bodies[i].structure;
            (s.position[0], s.orientation[0])
        };
        let axis_point = pos + turn * at_local;
        let at = surface_point(&w, branch_id, axis_point, outward);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let res = w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(branch_id),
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
    // Stage her ONCE for the stem too: the mid point nearest her now (at least
    // a metre from the butt end), a fixed outward side from that point, and
    // 1.0 m of stand-off from its surface point — the loop never re-derives
    // either from her body.
    let stem_id = stems_of(&w).into_iter().next().expect("the stem a solid");
    // The lowest mid point (1 m from either end of the pith arc): where she
    // can stand at ground level beside it, as for the branch above.
    let mid = {
        let solid = w.solids.bodies[&stem_id].clone();
        let (pos, turn) = {
            let s = &w.world.bodies[w.index(stem_id).unwrap()].structure;
            (s.position[0], s.orientation[0])
        };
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
    let stem_outward = {
        let s = &w.world.bodies[w.index(stem_id).unwrap()].structure;
        let axis_point = s.position[0] + s.orientation[0] * mid;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        (me - axis_point)
            .reject_from(axis_point.normalize())
            .normalize_or(DVec3::X)
    };
    let stem_outward = stage_at(&mut w, ada, &mut axe, stem_id, mid, stem_outward);
    for blow in 0..200 {
        if stems_of(&w).len() >= 2 {
            break;
        }
        axe = retake_axe(&mut w, ada, axe);
        let Some(i) = w.index(stem_id) else { break };
        let (pos, turn) = {
            let s = &w.world.bodies[i].structure;
            (s.position[0], s.orientation[0])
        };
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
