//! Born-solid crowns (W3-7, split from `trees_tests` for the 400-line rule): the mass
//! ledger helper, the notch-survives-the-fall test, and the mid-branch blow test.

use super::trees_tests::{
    axehand, cut_is_down, push_stem_down, put, stand, strike_until, tree_is_down, wait,
};
use super::*;
use creeer_net::message::Target;
use creeer_sim::trees::Tree;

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
    // `id` is a piece solid id: its world pose is its compound root's body
    // pose composed with its pose in the root frame.
    let (pos, turn) = w.piece_world_pose(id).expect("a piece pose");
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
#[allow(dead_code)]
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
    let res = w.apply(
        &Command::Strike {
            target: Target {
                body: Some(id),
                at,
                seen: now,
            },
            started: now,
        },
        Some(ada),
    );
    if let Err(e) = &res {
        eprintln!("STRIKEDBG rejected: {e}");
    }
    res.is_ok()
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
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);

    // The felled tree is told with its stump solid attached (never the empty solid).
    let (cuts, _) = w.trees_since(0);
    let cut = cuts
        .iter()
        .find(|c| c.id == t.id && cut_is_down(c))
        .expect("the felled tree told");
    assert!(
        !cut.solid.is_empty(),
        "the stump's solid is sent with the fall"
    );

    // Stump (standing-frame solid, unshifted) and butt (stem solid, recentered by the
    // fall: recover its shift from the piths' first points — the stump's pith is the
    // standing solid's own, the butt's is that pith shifted by the recentring. The
    // standing solid starts below ground now, so its first point is not at z = 0.)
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
    let shift = stump.pith[0] - butt.pith[0];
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
fn a_blow_on_a_down_branch_cuts_the_branch_where_it_lands() {
    let (mut w, ada, t, tree, east) = axehand();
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
    strike_until(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);
    wait(&mut w, ada, 900);
    push_stem_down(&mut w, t.id, east);
    wait(&mut w, ada, 600);

    // The lowest mid-branch point (30–80% of its arc) of any bonded branch of at
    // least 1.5 m arc: where a standing player can reach it, as in play.
    // Sister-supported branches first (their bonds carry no weight at rest,
    // so the landed crown does not shed the target before the blows land).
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
            let (pos, turn) = w.piece_world_pose(bond.branch)?;
            let (mut best, mut along) = (f64::INFINITY, 0.0f64);
            let mut acc = 0.0;
            for p in solid.pith.windows(2) {
                let seg = (p[1] - p[0]).length();
                acc += seg;
                let frac = acc / arc;
                let world = pos + turn * p[1];
                let height = (world - w.ground_under(world)).dot(world.normalize());
                if (0.3..=0.8).contains(&frac) && height < best {
                    best = height;
                    along = frac;
                }
            }
            let supported = w
                .solids
                .compound_cache
                .get(&bond.stem)
                .and_then(|c| c.pieces.iter().find(|(id, _, _, _, _, _, _)| *id == bond.branch))
                .is_some_and(|p| p.6);
            (best < f64::INFINITY).then_some((bond.branch, bond.stem, along, best, supported))
        })
        .min_by(|a, b| b.4.cmp(&a.4).then(a.3.total_cmp(&b.3)))
        .expect("a bonded branch with a reachable mid point");
    let (branch_id, stem_id, aim_frac, _low, _supported) = pick;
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
    let orig_branch_mass = w.solids.bodies[&branch_id].mass();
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
    // from its current pose each blow. Staged ONCE beside it (a spot inside
    // the pile ejects her: the crown is one solid body now), re-staged only
    // if a blow shifts her out of reach.
    let mut severed = false;
    let mut axe = axe;
    let outward = {
        let (bpos, bturn) = w.piece_world_pose(branch_id).expect("branch pose");
        let axis_now = bpos + bturn * at_local;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let prefer = (me - axis_now)
            .reject_from(axis_now.normalize())
            .normalize_or(DVec3::X);
        super::trees_tests_d::stage_at(&mut w, ada, &mut axe, branch_id, at_local, prefer)
    };
    for _blow in 0..160 {
        let Some((bpos, bturn)) = w.piece_world_pose(branch_id) else {
            break;
        };
        let axis_now = bpos + bturn * at_local;
        let at_now = surface_point(&w, branch_id, axis_now, outward);
        // The blow names the compound entity; the server finds the branch
        // piece the aimed point lies on.
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        let res = w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(stem_id),
                    at: at_now,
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
        wait(&mut w, ada, 35);
        // Parted where aimed: the stub has lost the outer wood and a new
        // solid (the outer piece) exists. (Detection only stops the loop;
        // the span asserts below verify the sever was at the aimed station.
        // The stub keeps the branch's solid id and its bond.)
        let stub_mass = w.solids.bodies.get(&branch_id).map_or(0.0, |s| s.mass());
        if stub_mass < 0.85 * orig_branch_mass
            && w.solids.bodies.keys().any(|id| !before_keys.contains(id))
        {
            severed = true;
            break;
        }
    }
    assert!(
        severed,
        "160 blows at the branch did not part it where aimed"
    );
    // The stub stays bonded under the branch's own solid id; the outer piece
    // is a new free solid.
    let stub = branch_id;
    assert!(
        w.solids
            .bonds
            .iter()
            .any(|b| b.branch == stub && b.stem == stem_id),
        "the stub still bonded to the stem"
    );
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
    // The outer piece: the new solid whose wood mass matches what the stub
    // lost (a cascade-shed neighbour's mass will not).
    let lost = orig_branch_mass - w.solids.bodies[&stub].mass();
    let outer_id = *w
        .solids
        .bodies
        .iter()
        .filter(|(id, _)| !before_keys.contains(id) && **id != stub)
        .min_by(|a, b| {
            (a.1.mass() - lost)
                .abs()
                .total_cmp(&(b.1.mass() - lost).abs())
        })
        .map(|(id, _)| id)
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
