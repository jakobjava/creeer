//! Born-solid crowns (W3-7, split from `trees_tests` for the 400-line rule): the mass
//! ledger helper, the notch-survives-the-fall test, and the mid-branch blow test.

use super::trees_tests::{
    axehand, cut_is_down, push_stem_down, stand, strike_until, tree_is_down, wait,
};
use super::trees_tests_d::{laid_mass, surface_point, tree_ledger};
use super::*;
use creeer_net::message::Target;
use creeer_sim::trees::Tree;

/// The mass ledger of a tree in this world (kg): the stump solid and every solid body's
/// wood, the foliage still riding node bonds, and everything laid loose (chips).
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
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    // Accounted mass before the back cut (as in the fall test above).
    let (standing_mass, extension_mass, crown_alloc, laid_at_capture) = {
        let solid = w
            .solids
            .bodies
            .get(&w.rooted_of(t.id).expect("rooted"))
            .expect("the played solid");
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

    // The felled tree is told as down, its stump as a body like any other.
    let cuts = w.trees_since(0).0;
    let cut = (cuts.iter())
        .find(|c| c.id == t.id && cut_is_down(c))
        .expect("the felled tree told");
    assert!(cut.solid.is_empty());
    let stump = w.rooted_of(t.id).expect("rooted");
    assert!(w.solid_drawn(stump).is_some(), "the stump is told");

    // Stump (standing-frame solid, unshifted) and butt (stem solid, recentered by the
    // fall: recover its shift from the piths' first points: the stump's is the standing
    // solid's own, which starts below ground; the butt's is that, recentred.)
    let stump = w
        .solids
        .bodies
        .get(&w.rooted_of(t.id).expect("rooted"))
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
    super::stump_tests::till_it_lies(&mut w, ada);

    // The lowest mid-branch point (30–80% of its arc) of any bonded branch of at
    // least 1.5 m arc: where a standing player can reach it, as in play.
    // Sister-supported branches first (their bonds carry no weight at rest,
    // so the landed crown does not shed the target before the blows land).
    let falling = super::trees_tests::falling_stem(&w, t.id);
    let pick = w
        .solids
        .bonds
        .iter()
        .filter(|bond| bond.stem == falling)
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
    // from its current pose each blow. Staged beside it (a spot inside the pile
    // ejects her: the crown is one solid body now) and RE-STAGED whenever a blow
    // is refused (GS-8 staging lesson, measured on W3-7: a landed crown rolls
    // under blows and once-per-target staging leaves her out of reach of a
    // moving target; assertions below are unchanged).
    let mut severed = false;
    let mut axe = axe;
    let mut outward = {
        let (bpos, bturn) = w.piece_world_pose(branch_id).expect("branch pose");
        let axis_now = bpos + bturn * at_local;
        let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
        let prefer = (me - axis_now)
            .reject_from(axis_now.normalize())
            .normalize_or(DVec3::X);
        super::trees_tests_d::stage_at(&mut w, ada, &mut axe, branch_id, at_local, prefer)
    };
    let span_of = |w: &ServerWorld, id: EntityId| -> f64 {
        let solid = &w.solids.bodies[&id];
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for c in solid.cells().iter() {
            lo = lo.min(c.bounds.0.z);
            hi = hi.max(c.bounds.1.z);
        }
        hi - lo
    };
    for _blow in 0..160 {
        axe = super::trees_tests_d::retake_axe(&mut w, ada, axe);
        let Some((bpos, bturn)) = w.piece_world_pose(branch_id) else {
            break;
        };
        let axis_now = bpos + bturn * at_local;
        let aim_side = (outward + axis_now.normalize()).normalize();
        // (Beside the notch once that is open: it struck at the hole thirty times over.)
        let aside = aim_side.cross(bturn * DVec3::Z).normalize_or(DVec3::X);
        let at_now = [0.0, 0.006, -0.006, 0.012, -0.012, 0.02, -0.02, 0.03, -0.03]
            .into_iter()
            .map(|off| axis_now + aside * off)
            .find_map(|p| Some(surface_point(&w, branch_id, p, aim_side)).filter(|at| *at != p))
            .unwrap_or(axis_now);
        let turn = super::stump_tests::axe_across(&mut w, ada, branch_id);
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
            // Re-stand beside the branch where it now lies, preferring the side
            // she already faces; no side reachable, wait and retry next blow.
            if let Some(dir) = super::trees_tests_d::try_stage_at(
                &mut w, ada, &mut axe, branch_id, at_local, outward,
            ) {
                outward = dir;
            } else {
                wait(&mut w, ada, 30);
            }
            continue;
        }
        super::tools_items_tests3::steer_held_turn(&mut w, ada, turn, 35);
        // Parted where aimed: the stub has shortened past the cut station and a
        // new solid (the outer piece) exists (a tapered tip at 70–80% of arc
        // holds <15% of the branch's mass, so check span rather than mass).
        // (Detection only stops the loop; the span asserts below verify the
        // sever was at the aimed station.)
        if w.solids.bodies.contains_key(&branch_id)
            && span_of(&w, branch_id) < 0.90 * orig_span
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
    // Candidates are this tree's severed matter only (foliage seed): staging
    // teleports materialise neighbouring trees whose pieces also appear.
    let outer_id = *w
        .solids
        .bodies
        .iter()
        .filter(|(id, _)| {
            !before_keys.contains(id) && **id != stub && w.solids.foliage.get(id) == Some(&t.seed)
        })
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
