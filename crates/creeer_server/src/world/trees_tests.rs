//! Trees in the world (G1.7, ADR-0031): a character walks into a trunk; a tree notched on one side
//! and cut from the other goes over away from its feller, on its hinge, losing no mass; a felled
//! trunk is limbed and bucked, its mass kept; a save keeps what was done.

use super::tests::world;
use super::*;
use creeer_net::message::Target;
use creeer_sim::trees::{Standing, Tree};

/// The nearest standing tree to the spawn of 15–30 cm, grown.
pub(super) fn a_tree(w: &ServerWorld) -> (Standing, Tree) {
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let spawn = w.spawn();
    let mut near: Vec<Standing> = (forest.cells_near(spawn, 40.0).into_iter())
        .flat_map(|c| forest.in_cell(&w.terrain, c))
        .filter(|t| {
            if t.species != 0 || !(0.20..0.28).contains(&t.dbh) {
                return false;
            }
            let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
            (t.turn * forest.grow(t).above(0.7).1).dot(east) >= 0.0
        })
        .collect();
    near.sort_by(|a, b| {
        (a.base - spawn)
            .length()
            .total_cmp(&(b.base - spawn).length())
    });
    let t = near[0];
    (t, forest.grow(&t))
}

/// Avatar `ada` stood (anew) at the ground beside tree `t`, `away` m from its axis on `side`
/// (unit, across its stem).
pub(super) fn stand(w: &mut ServerWorld, ada: EntityId, t: &Standing, side: DVec3, away: f64) {
    let feet = w.ground_under(t.base + side * away);
    put(w, ada, feet);
    wait(w, ada, 30);
}

/// Avatar `ada` moved to stand on `feet`, at rest.
pub(super) fn put(w: &mut ServerWorld, ada: EntityId, feet: DVec3) {
    let i = w.index(ada).unwrap();
    let up = feet.normalize();
    let delta = {
        let body = &mut w.world.bodies[i];
        let s = &mut body.structure;
        let was = s.position[0];
        s.position[0] =
            feet + up * (character::body(feet, up, DT).structure.position[0] - feet).length();
        s.orientation[0] = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Y, up);
        s.velocity[0] = DVec3::ZERO;
        s.angular_velocity[0] = DVec3::ZERO;
        let delta = s.position[0] - was;
        body.solver.reset_history(&body.structure);
        body.wake();
        delta
    };
    // What she holds moves with her (a teleport, not a throw): left behind, the
    // grip would tear it from her hands within half a second.
    if let Some(load) = w.carried(ada)
        && let Some(j) = w.index(load)
    {
        let held = &mut w.world.bodies[j];
        held.structure.position[0] += delta;
        held.structure.velocity[0] = DVec3::ZERO;
        held.structure.angular_velocity[0] = DVec3::ZERO;
        held.solver.reset_history(&held.structure);
        held.wake();
    }
    w.lay_trunks_now();
}

pub(super) fn wait(w: &mut ServerWorld, ada: EntityId, n: u64) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

/// Swings at tree `t` at `height` until `done` or `most` blows: the blows, and the slowest
/// step (ms).
pub(super) fn chop(
    w: &mut ServerWorld,
    ada: EntityId,
    t: &Standing,
    most: u32,
    done: impl Fn(&ServerWorld) -> bool,
) -> (u32, f64) {
    let mut worst: f64 = 0.0;
    for blow in 1..=most {
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let strike = Command::StrikeTree {
            tree: t.id,
            height: 0.7,
            started: now,
        };
        w.apply(&strike, Some(ada)).unwrap();
        for _ in 0..120 {
            w.steer(ada, &AvatarInput::default());
            let started = std::time::Instant::now();
            w.step();
            worst = worst.max(started.elapsed().as_secs_f64() * 1e3);
            if done(w) {
                return (blow, worst);
            }
        }
    }
    panic!("not done in {most} blows");
}

/// A world with ada beside a tree, the axe in hand, and the tree with its frame's east.
pub(super) fn feller() -> (ServerWorld, EntityId, Standing, Tree, DVec3) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    super::tools_items_tests::steel_axe(&mut w, ada);
    let (t, tree) = a_tree(&w);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    (w, ada, t, tree, east)
}

#[test]
fn a_character_walks_into_a_trunk_and_stops() {
    let (mut w, ada, t, tree, east) = feller();
    stand(&mut w, ada, &t, east, 3.0);
    let walk = AvatarInput {
        walk: -east * 1.5,
        ..AvatarInput::default()
    };
    for _ in 0..240 {
        w.steer(ada, &walk);
        w.step();
    }
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let off = at - t.base;
    let across = (off - t.base.normalize() * off.dot(t.base.normalize())).length();
    assert!(
        across > tree.radius(1.0),
        "walked into the stem: {across:.2} m"
    );
    assert!(off.dot(east) > 0.0, "still on its side");
}

/// The mass ledger of a tree in this world (kg): the stump solid and every solid body's
/// wood, the foliage still riding node bonds, and everything laid loose (chips).
pub(super) fn tree_ledger(w: &ServerWorld, tree_id: u64) -> f64 {
    let stump = w.solids.standing.get(&tree_id).map_or(0.0, |s| s.mass());
    let bodies: f64 = w.solids.bodies.values().map(|s| s.mass()).sum();
    let foliage: f64 = w.solids.bonds.iter().map(|b| b.foliage_kg).sum();
    let laid: f64 = w.items.laid.values().map(|(item, ..)| item.mass()).sum();
    stump + bodies + foliage + laid
}

/// Everything laid loose in the world (kg of items on the ground).
pub(super) fn laid_mass(w: &ServerWorld) -> f64 {
    w.items.laid.values().map(|(item, ..)| item.mass()).sum()
}

/// The world surface point of `id`'s solid cast from `outside` (a world point 0.5 m out
/// from `axis_point` along `outward`) towards the solid: where a player's aim lands.
pub(super) fn surface_point(
    w: &ServerWorld,
    id: EntityId,
    axis_point: DVec3,
    outward: DVec3,
) -> DVec3 {
    let i = w.index(id).expect("there");
    let s = &w.world.bodies[i].structure;
    let (pos, turn) = (s.position[0], s.orientation[0]);
    let solid = w.solids.bodies.get(&id).expect("a solid");
    let inv = turn.conjugate();
    let origin = inv * (axis_point + outward * 0.5 - pos);
    let dir = (inv * -outward).normalize_or(DVec3::NEG_X);
    solid
        .raycast(origin, dir, 2.0)
        .map_or(axis_point, |h| pos + turn * h.point)
}

/// Strikes `id` at world `at` with ada's axe (re-taking it if a blow tore it loose),
/// standing on the ground `off` m out from the point towards where ada already stands.
/// Returns true when the strike command was accepted.
pub(super) fn strike_at(
    w: &mut ServerWorld,
    ada: EntityId,
    axe: EntityId,
    id: EntityId,
    at: DVec3,
    off: f64,
) -> bool {
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let side = (me - at).reject_from(at.normalize()).normalize_or(DVec3::X);
    let feet = w.ground_under(at + side * off);
    put(w, ada, feet);
    wait(w, ada, 10);
    if w.carried(ada) != Some(axe)
        && let Some(item) = w.remove_item(axe)
    {
        w.put_in_hands(ada, item).ok();
        wait(w, ada, 30);
    }
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    )
    .is_ok()
}

#[test]
fn notched_on_one_side_and_cut_from_the_other_it_falls_away_from_its_feller() {
    let (mut w, ada, t, tree, east) = feller();
    let r = tree.radius(0.7);
    // The notch, from the east, half through.
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    let (notch, _) = chop(&mut w, ada, &t, 400, half);
    // The mass accounted before the back cut: the played standing solid, the stem
    // extension above its promoted top (the same constructor the fall spawns), the
    // crown allocation above the cut height, and the chips already lying.
    let (standing_mass, extension_mass, crown_alloc, laid_at_capture) = {
        let solid = w.solids.standing.get(&t.id).expect("the played solid");
        let top_z = solid
            .bounds()
            .map_or(tree.height, |(_, hi)| hi.z)
            .min(tree.height);
        let wood = w.forest().unwrap().species[usize::from(t.species)]
            .wood
            .clone();
        let extension = tree.stem_solid(top_z, tree.height, &wood).mass();
        let crown: f64 = tree
            .nodes
            .iter()
            .filter(|n| n.z > 0.7)
            .flat_map(|n| n.branches.iter())
            .map(|b| b.wood + b.foliage)
            .sum();
        (solid.mass(), extension, crown, laid_mass(&w))
    };
    // The back cut, from the west, until it goes.
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let felled = |w: &ServerWorld| w.trees.felled.contains_key(&t.id);
    let (back, worst) = chop(&mut w, ada, &t, 400, felled);
    let id = *w
        .solids
        .stems
        .iter()
        .find(|(_, tree_id)| **tree_id == t.id)
        .map(|(id, _)| id)
        .expect("its stem a born solid body");
    // No mass lost at the fall: stump solid + stem and branch solids + foliage on the
    // node bonds + the chips every blow laid = the standing solid, its extension above
    // the promoted top, the crown allocation above the cut, and those chips. (The old
    // assert against `Tree::above` pinned the analytic stem integral; the falling stem
    // is now the played solid's own frustums, measured 0.97–1.07× that integral.)
    let ledger = tree_ledger(&w, t.id);
    let expected = standing_mass + extension_mass + crown_alloc + laid_at_capture;
    assert!(
        (ledger - expected).abs() < 1e-9 * expected,
        "mass ledger at the fall: {ledger} kg accounted, {expected} kg before it \
         (standing {standing_mass}, extension {extension_mass}, crown {crown_alloc}, laid {laid_at_capture})"
    );
    assert!(w.trees.hinged.contains(&id));
    // It falls, and lies to the east, its hinge let go.
    wait(&mut w, ada, 900);
    let s = &w.world.bodies[w.index(id).unwrap()].structure;
    let top_local = w.solids.bodies[&id]
        .pith
        .iter()
        .copied()
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .expect("pith");
    let top = s.position[0] + s.orientation[0] * top_local;
    let up = t.base.normalize();
    let lean = (s.orientation[0] * DVec3::Z).dot(up);
    println!(
        "{:.0} cm {}: notch {notch} blows, back cut {back}; worst step {worst:.1} ms; lies {:.0}° \
         from upright, its top {:.1} m east",
        tree.dbh * 100.0,
        w.forest().unwrap().species[usize::from(t.species)].name,
        creeer_math::det::acos(lean).to_degrees(),
        (top - t.base).dot(east)
    );
    assert!(w.trees.hinged.is_empty(), "the hinge let go");
    assert!(lean < 0.5, "lying down: {lean}");
    assert!(
        (top - t.base).dot(east) > 0.5 * tree.height,
        "fell to the east"
    );
}

/// Cut-face vertices of `solid` (tree frame: `solid` cells plus `shift`) that lie in the
/// notch band (within 0.4 m vertically of `z`), off the stem axis by more than
/// `min_radial`, on the `side` half (unit in tree frame): the played notch's own faces,
/// not the sever plane's.
fn notch_face_points(
    solid: &creeer_sim::solid::SolidBody,
    tree: &Tree,
    z: f64,
    side: DVec3,
    shift: DVec3,
) -> Vec<DVec3> {
    use creeer_sim::solid::FaceSurface;
    let mut out = Vec::new();
    for cell in solid.cells().iter() {
        for (fi, face) in cell.faces.iter().enumerate() {
            if face.surface != FaceSurface::CutWood || cell.face_area(fi) <= 0.0 {
                continue;
            }
            for &vi in &face.ring {
                let p = cell.vertices[vi] + shift;
                if (p.z - z).abs() > 0.4 {
                    continue;
                }
                let off = p - tree.centreline_at(p.z);
                if off.length() > 0.3 * tree.radius(z) && off.dot(side) > 0.0 {
                    out.push(p);
                }
            }
        }
    }
    out
}

#[test]
fn a_tree_that_goes_over_keeps_its_notch_on_stump_and_butt() {
    let (mut w, ada, t, tree, east) = feller();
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
    chop(&mut w, ada, &t, 400, half);
    // Accounted mass before the back cut (as in the fall test above).
    let (standing_mass, extension_mass, crown_alloc, laid_at_capture) = {
        let solid = w.solids.standing.get(&t.id).expect("the played solid");
        let top_z = solid
            .bounds()
            .map_or(tree.height, |(_, hi)| hi.z)
            .min(tree.height);
        let wood = w.forest().unwrap().species[usize::from(t.species)]
            .wood
            .clone();
        let crown: f64 = tree
            .nodes
            .iter()
            .filter(|n| n.z > 0.7)
            .flat_map(|n| n.branches.iter())
            .map(|b| b.wood + b.foliage)
            .sum();
        (
            solid.mass(),
            tree.stem_solid(top_z, tree.height, &wood).mass(),
            crown,
            laid_mass(&w),
        )
    };
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let felled = |w: &ServerWorld| w.trees.felled.contains_key(&t.id);
    chop(&mut w, ada, &t, 400, felled);

    // The felled tree is told with its stump solid attached (never the empty solid).
    let (cuts, _) = w.trees_since(0);
    let cut = cuts
        .iter()
        .find(|c| c.id == t.id && c.felled)
        .expect("the felled tree told");
    assert!(
        !cut.solid.is_empty(),
        "the stump's solid is sent with the fall"
    );

    // Stump (standing-frame solid, unshifted) and butt (stem solid, recentered by the
    // fall's commit: recover its shift from the pith's first point, the standing
    // solid's first pith point at z = 0 on the centreline).
    let stump = w
        .solids
        .standing
        .get(&t.id)
        .expect("the stump solid")
        .clone();
    let stem_id = *w
        .solids
        .stems
        .iter()
        .find(|(_, tree_id)| **tree_id == t.id)
        .map(|(id, _)| id)
        .expect("the falling stem solid");
    let butt = w.solids.bodies[&stem_id].clone();
    let shift = tree.centreline_at(0.0) - butt.pith[0];
    // The notch side in tree frame: world east turned back through the leaned frame.
    let species = &w.forest().unwrap().species[usize::from(t.species)];
    let leaned =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let side = (leaned.conjugate() * east).normalize_or(DVec3::X);
    let stump_notch = notch_face_points(&stump, &tree, 0.7, side, DVec3::ZERO);
    let butt_notch = notch_face_points(&butt, &tree, 0.7, side, shift);
    assert!(
        !stump_notch.is_empty(),
        "the stump lost the notch: no cut faces at the notch"
    );
    assert!(
        !butt_notch.is_empty(),
        "the butt lost the notch: no cut faces at the notch"
    );
    // The two severed faces line up: stump and butt share vertices (the same plane
    // clipping both, at the same tree-frame points).
    let stump_verts: Vec<DVec3> = stump
        .cells()
        .iter()
        .flat_map(|c| c.vertices.iter().copied())
        .collect();
    // Within the sever kerf (2 µm slab) plus clip rounding: faces line up to 0.1 mm.
    let shared = butt
        .cells()
        .iter()
        .flat_map(|c| c.vertices.iter().map(|v| *v + shift))
        .filter(|p| stump_verts.iter().any(|q| (p - q).length_squared() < 1e-8))
        .count();
    assert!(
        shared >= 3,
        "stump and butt faces do not line up ({shared} shared vertices)"
    );
    // And the sever removed nothing but its 2 µm kerf (laid as chips): the ledger closes.
    let ledger = tree_ledger(&w, t.id);
    let expected = standing_mass + extension_mass + crown_alloc + laid_at_capture;
    assert!(
        (ledger - expected).abs() < 1e-9 * expected,
        "mass ledger: {ledger} accounted vs {expected} before the fall"
    );
}

#[test]
fn a_blow_on_a_felled_branch_cuts_the_branch_where_it_lands() {
    let (mut w, ada, t, tree, east) = feller();
    let axe = w.carried(ada).expect("the axe in hand");
    let r = tree.radius(0.7);
    // Notch from the east, then the back cut from the west (as in the fall test): with a
    // colliding crown a tree notched from one side alone can hang up in its neighbours,
    // which is real physics but not this test's subject.
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    chop(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let felled = |w: &ServerWorld| w.trees.felled.contains_key(&t.id);
    chop(&mut w, ada, &t, 400, felled);
    wait(&mut w, ada, 900);

    // The lowest mid-branch point (30–80% of its arc) of any bonded branch of at
    // least 1.5 m arc: where a standing player can reach it, as in play.
    let pick = w
        .solids
        .bonds
        .iter()
        .filter_map(|bond| {
            let solid = w.solids.bodies.get(&bond.branch)?;
            let arc: f64 = solid.pith.windows(2).map(|p| (p[1] - p[0]).length()).sum();
            if arc < 1.5 {
                return None;
            }
            let i = w.index(bond.branch)?;
            let s = &w.world.bodies[i].structure;
            let (mut best, mut along) = (f64::INFINITY, 0.0f64);
            let mut acc = 0.0;
            for p in solid.pith.windows(2) {
                let seg = (p[1] - p[0]).length();
                acc += seg;
                let frac = acc / arc;
                let world = s.position[0] + s.orientation[0] * p[1];
                let height = (world - w.ground_under(world)).dot(world.normalize());
                if (0.3..=0.8).contains(&frac) && height < best {
                    best = height;
                    along = frac;
                }
            }
            (best < f64::INFINITY).then_some((bond.branch, bond.stem, along, best))
        })
        .min_by(|a, b| a.3.total_cmp(&b.3))
        .expect("a bonded branch with a reachable mid point");
    let (branch_id, stem_id, aim_frac, _low) = pick;
    let arc = {
        let solid = &w.solids.bodies[&branch_id];
        solid
            .pith
            .windows(2)
            .map(|p| (p[1] - p[0]).length())
            .sum::<f64>()
    };
    let orig_span = {
        let solid = &w.solids.bodies[&branch_id];
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for c in solid.cells().iter() {
            lo = lo.min(c.bounds.0.z);
            hi = hi.max(c.bounds.1.z);
        }
        hi - lo
    };
    let ledger_before = tree_ledger(&w, t.id);
    let at_local = {
        let solid = &w.solids.bodies[&branch_id];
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
    let before_keys: std::collections::BTreeSet<EntityId> =
        w.solids.bodies.keys().copied().collect();

    // Strike the branch where the crosshair lands until it parts there, re-aiming
    // from its current pose each blow.
    let mut severed = false;
    for _blow in 0..160 {
        let Some(i) = w.index(branch_id) else { break };
        let (bpos, bturn) = {
            let s = &w.world.bodies[i].structure;
            (s.position[0], s.orientation[0])
        };
        let axis_now = bpos + bturn * at_local;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let outward = (me - axis_now)
            .reject_from(axis_now.normalize())
            .normalize_or(DVec3::X);
        let at_now = surface_point(&w, branch_id, axis_now, outward);
        if !strike_at(&mut w, ada, axe, branch_id, at_now, 0.9) {
            continue;
        }
        wait(&mut w, ada, 120);
        if !w.solids.bonds.iter().any(|b| b.branch == branch_id) {
            severed = true;
            break;
        }
    }
    assert!(
        severed,
        "160 blows at the branch did not part it where aimed"
    );
    // The stub stays bonded (its bond now names the new stub fragment); the outer
    // piece is a new free solid.
    let stub = w
        .solids
        .bonds
        .iter()
        .find(|b| b.stem == stem_id && !before_keys.contains(&b.branch))
        .map(|b| b.branch)
        .expect("the stub still bonded to the stem");
    let span = |w: &ServerWorld, id: EntityId| -> f64 {
        let solid = &w.solids.bodies[&id];
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for c in solid.cells().iter() {
            lo = lo.min(c.bounds.0.z);
            hi = hi.max(c.bounds.1.z);
        }
        hi - lo
    };
    let stub_span = span(&w, stub);
    let outer_id = *w
        .solids
        .bodies
        .keys()
        .find(|id| !before_keys.contains(id) && **id != stub)
        .expect("the outer piece a new solid");
    let outer_span = span(&w, outer_id);
    assert!(
        (stub_span / orig_span - aim_frac).abs() < 0.25
            && (outer_span / orig_span - (1.0 - aim_frac)).abs() < 0.25,
        "severed at stub {stub_span:.2} m + outer {outer_span:.2} m of {orig_span:.2} m \
         (aimed at {:.0}% of the arc)",
        aim_frac * 100.0
    );
    assert!(
        stub_span > 0.05 && outer_span > 0.05,
        "both pieces have length: stub {stub_span:.2}, outer {outer_span:.2}"
    );
    // The ledger over the whole tree closes to 1e-9 (wood, foliage and chips).
    let ledger_after = tree_ledger(&w, t.id);
    assert!(
        (ledger_after - ledger_before).abs() < 1e-9 * ledger_before,
        "branch blow ledger: {ledger_before} -> {ledger_after} kg"
    );
}

#[test]
fn a_branch_bond_holds_under_load_and_severs_above_its_strength() {
    let (mut w, ada, t, tree, east) = feller();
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
    chop(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let felled = |w: &ServerWorld| w.trees.felled.contains_key(&t.id);
    chop(&mut w, ada, &t, 400, felled);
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
    let (mut w, ada, t, tree, east) = feller();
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
    chop(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let felled = |w: &ServerWorld| w.trees.felled.contains_key(&t.id);
    chop(&mut w, ada, &t, 400, felled);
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

#[test]
fn a_save_keeps_what_was_done_to_the_trees() {
    let (mut w, ada, t, tree, east) = feller();
    stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
    chop(&mut w, ada, &t, 3, |_| {
        false.then_some(()).is_some() || true
    });
    let save = w.to_save();
    let back = ServerWorld::from_save(
        creeer_data::Data::base(),
        creeer_sim::save::Save::from_bytes(&save.to_bytes()).unwrap(),
        super::tests::terrain(),
    );
    assert_eq!(back.trees.cuts, w.trees.cuts);
    assert_eq!(back.trees.trunks, w.trees.trunks);
    assert_eq!(back.to_save().to_bytes(), save.to_bytes());
    assert_eq!(back.trees_since(0).0, w.trees_since(0).0);
}

#[test]
fn a_branch_carried_into_a_trunk_stays_steady_in_the_hands() {
    // (Found by a test walking a branch through the forest: it spun up to 145 rad/s.)
    let (mut w, ada, t, tree, east) = feller();
    stand(&mut w, ada, &t, east, 2.5);
    let stick = creeer_sim::items::Piece::solid(
        "spruce_green",
        800.0,
        creeer_sim::items::Form::Rod {
            radius: 0.02,
            length: 1.2,
        },
    );
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let held = w.add_item(
        creeer_sim::items::Item::Piece(stick, Vec::new()),
        at + east * 0.6,
        false,
    );
    let hold = w.world.bodies[w.index(held).unwrap()].structure.position[0];
    // The feller's spawned axe down first: hands take one thing (W3-4).
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.take_hold(ada, (w.index(held).unwrap(), 0), hold).unwrap();
    wait(&mut w, ada, 60);
    let walk = AvatarInput {
        walk: -east * 1.3,
        ..AvatarInput::default()
    };
    let mut most: f64 = 0.0;
    for _ in 0..300 {
        w.steer(ada, &walk);
        w.step();
        if let Some(i) = w.carried(ada).and_then(|c| w.index(c)) {
            most = most.max(w.world.bodies[i].structure.angular_velocity[0].length());
        }
    }
    let at = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    println!(
        "most spin {most:.1} rad/s; held: {}; {:.2} m from the stem",
        w.carried(ada).is_some(),
        (at - t.base).length()
    );
    assert!(most < 10.0, "spins at {most} rad/s");
    let _ = tree;
}

/// Trees that do not load stop the world being made, as its species do. They were dropped for
/// a world without a forest: a tool built before `flora/trees.ron` gained a field, run on the
/// data after, did so, and the stress scene `server` gave another hash on "the same binary"
/// (G2.11). Here the base's trees with a field this build does not know.
#[test]
#[should_panic(expected = "the packs' trees load")]
fn trees_that_do_not_load_stop_the_world_being_made() {
    let mut base = creeer_data::Data::base().packs()[0].clone();
    let trees = base
        .files
        .get_mut("flora/trees.ron")
        .expect("the base's trees");
    *trees = trees.replace("fresh:", "unknown: 0.0, fresh:");
    let data = creeer_data::Data::from_packs(base, Vec::new()).expect("the packs");
    let _ = ServerWorld::new(Arc::new(data), super::tests::terrain(), "planets/home.ron");
}
