//! Compound cache and hinge-load acceptance (split from `trees_tests_e` for
//! the 400-line rule): the severance cache matches recomputation and a cut
//! invalidates it; a thick hinge holds longer than a thin one.

use super::trees_tests::{axehand, wait};
use super::trees_tests_d::down_directly;
use super::*;
use creeer_math::glam::{DQuat, DVec2};
use creeer_sim::solid::{FaceSurface, SolidCut};

/// Total mass and centre (root frame) recomputed from the solids directly,
/// independent of the cache's own summing code path.
fn recomputed(w: &ServerWorld, root: EntityId) -> (f64, DVec3) {
    let mut total = 0.0;
    let mut centre = DVec3::ZERO;
    let mut add = |pid: EntityId, pos: DVec3, turn: DQuat, foliage: f64| {
        let solid = &w.solids.bodies[&pid];
        let (m, c, _) = solid.mass_properties();
        let centre_i = pos + turn * c;
        total += m + foliage;
        centre += centre_i * (m + foliage);
    };
    add(root, DVec3::ZERO, DQuat::IDENTITY, 0.0);
    for bond in w.solids.bonds.iter().filter(|b| b.stem == root) {
        let (_, pos, turn) = w.solids.piece_pose[&bond.branch];
        add(bond.branch, pos, turn, bond.foliage_kg);
    }
    (total, centre / total)
}

#[test]
fn compound_cache_matches_recomputed_mass_and_centre() {
    let (mut w, _ada, t, tree, _east) = axehand();
    let root = down_directly(&mut w, &t, &tree);
    assert!(
        w.compound_cache_fresh(root),
        "the fall builds the severance cache with the body"
    );
    let cache = w.solids.compound_cache[&root].clone();
    let (total, centre) = recomputed(&w, root);
    assert!(
        (cache.total_mass - total).abs() < 1e-12 * total,
        "cached total {} vs recomputed {total}",
        cache.total_mass
    );
    assert!(
        (cache.centre_root - centre).length() < 1e-12,
        "cached centre {:?} vs recomputed {centre:?}",
        cache.centre_root
    );
    // Per piece: cached mass (with foliage) and centre recompute identically.
    for (pid, _rev, mass, centre_i, lo, hi) in &cache.pieces {
        let (pos, turn) = if *pid == root {
            (DVec3::ZERO, DQuat::IDENTITY)
        } else {
            let (_, p, t) = w.solids.piece_pose[pid];
            (p, t)
        };
        let solid = &w.solids.bodies[pid];
        let (wood, cen, _) = solid.mass_properties();
        let foliage = w
            .solids
            .bonds
            .iter()
            .find(|b| b.branch == *pid)
            .map_or(0.0, |b| b.foliage_kg);
        assert!(
            (mass - (wood + foliage)).abs() < 1e-12 * (wood + foliage).max(1.0),
            "piece {pid:?} cached mass {mass}"
        );
        assert!(
            (*centre_i - (pos + turn * cen)).length() < 1e-12,
            "piece {pid:?} cached centre"
        );
        assert!((hi - lo).length() > 0.0, "piece {pid:?} has an AABB");
    }
}

#[test]
fn a_thick_hinge_holds_longer_than_a_thin_one() {
    // The same tree felled twice over, differing only in how much wood the
    // notch took out (the hinge strip left between notch and back cut): the
    // thin hinge's section modulus is far smaller, so its fibres tear a few
    // degrees into the lean; the thick hinge holds until well through the
    // fall. Both trees are on a clear eastern corridor (no neighbour to
    // drape on), felled toward the east.
    fn run(front_frac: f64, back_frac: f64) -> (f64, u64, f64, u64) {
        let (mut w, ada, t, tree, east) = {
            let mut w = super::tests::world();
            let ada = w.avatar_of("ada");
            super::tools_items_tests::steel_axe(&mut w, ada);
            let forest = std::sync::Arc::clone(w.forest().expect("the packs have trees"));
            let spawn = w.spawn();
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
            // GS-9 staging: the severed butt rests on its conjugate stump
            // face (not the old flat statics top), so it tips only if its
            // mass centre stands ahead of the hinge pivot — among corridor-
            // clear spruces pick the one whose mass centre stands farthest
            // ahead of its cut, and fall along that lean (the thin/thick
            // comparison itself is unchanged).
            let mut best: Option<(f64, creeer_sim::trees::Standing, DVec3)> = None;
            for cand in &pool {
                if cand.species != 0 || !(0.20..0.28).contains(&cand.dbh) {
                    continue;
                }
                let grown = forest.grow(cand);
                let species = &forest.species[usize::from(cand.species)];
                let leaned = creeer_sim::trees::spine::leaned_stem_turn(
                    cand.turn,
                    cand.seed,
                    species.form.trunk_curve,
                );
                let com_world = cand.base + leaned * grown.above(0.7).1;
                let cut_world = cand.base + leaned * grown.centreline_at(0.7);
                let fall = (com_world - cut_world)
                    .reject_from(cut_world.normalize())
                    .normalize_or(DVec3::X);
                let ahead =
                    (com_world - cut_world).dot(fall) - 0.3 * grown.radius(0.7);
                let (mut s, mut ok) = (0.0, true);
                while s < grown.height {
                    let p = cand.base + fall * s;
                    if s >= 2.0
                        && pool
                            .iter()
                            .any(|u| u.id != cand.id && (u.base - p).length() < 3.0)
                    {
                        ok = false;
                        break;
                    }
                    s += 2.0;
                }
                if ok && best.as_ref().is_none_or(|(b, _, _)| ahead > *b) {
                    best = Some((ahead, *cand, fall));
                }
            }
            let (_ahead, t, east) =
                best.expect("a spruce with a clear fall corridor along its lean");
            let tree = forest.grow(&t);
            (w, ada, t, tree, east)
        };
        let forest = w.forest().expect("the packs have trees").clone();
        let species = &forest.species[usize::from(t.species)];
        let leaned =
            creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
        let toward_local = leaned.conjugate() * east;
        let toward2 = DVec2::new(toward_local.x, toward_local.y).normalize();
        let az = creeer_math::det::atan2(toward2.y, toward2.x);
        let r = tree.radius(0.7);
        let sr = tree.surface_radius(0.7);
        let mut notches = vec![(az, notch_vol(r, front_frac * sr))];
        if back_frac > 0.0 {
            notches.push((az + std::f64::consts::PI, notch_vol(r, back_frac * sr)));
        }
        let _ = &notches;
        // Staged as real wedges on the materialised stem piece (GS-9), at
        // the depths the old cut summary named.
        let root = w.ensure_rooted(t.id).expect("the rooted tree");
        let mut solid = w.solids.bodies[&root].clone();
        for &(az_here, frac) in &[(az, front_frac), (az + std::f64::consts::PI, back_frac)] {
            if frac <= 0.0 {
                continue;
            }
            let from = DVec3::new(
                creeer_math::det::cos(az_here),
                creeer_math::det::sin(az_here),
                0.0,
            );
            let point = tree.centreline_at(0.7) + from * sr;
            solid.apply(creeer_sim::solid::SolidCut::Wedge {
                point,
                into: -from,
                edge: DVec3::Z.cross(from).normalize_or(DVec3::Y),
                depth: frac * sr,
                half_angle: std::f64::consts::FRAC_PI_4 * 0.5,
                half_width: (r * 1.5).max(0.20),
                surface: creeer_sim::solid::FaceSurface::CutWood,
            });
        }
        let pivot = tree.centreline_at(0.7);
        let area = solid
            .slice_section(pivot, DVec3::Z)
            .map_or(0.0, |sec| sec.area);
        w.replace_stem_piece(root, solid);
        let pivot2 = pivot.truncate() + toward2 * (r * 0.3);
        w.go_over(t.id, (&t, &tree), 0.7, Some((pivot2, toward2)));
        let stem = w.tree_parts()[0];
        let angle = |w: &ServerWorld| -> f64 {
            let i = w.index(stem).expect("stem body");
            let s = &w.world.bodies[i].structure;
            (s.orientation[0] * DVec3::Z)
                .angle_between(s.position[0].normalize())
                .to_degrees()
        };
        let (mut released, mut flat, mut tear_angle) = (u64::MAX, u64::MAX, 0.0f64);
        // A feller's push after the back cut (GS-9 staging): on conjugate
        // sever faces the butt can creep-balance on face friction for
        // minutes (measured ~2° in 2400 ticks), where the old flat statics
        // top tipped it at once. The push starts the fall the hinge then
        // governs — thin tears under the load, thick at notch closure.
        {
            let idx = w.index(stem).expect("stem body");
            let body = &mut w.world.bodies[idx];
            let up = body.structure.position[0].normalize();
            body.structure.angular_velocity[0] += up.cross(east).normalize_or(up) * 0.35;
            body.wake();
        }
        for tick in 1..=2400u64 {
            wait(&mut w, ada, 1);
            if released == u64::MAX && !w.hinged_part(stem) {
                released = tick;
                tear_angle = angle(&w);
            }
            if angle(&w) > 80.0 {
                flat = tick;
                break;
            }
        }
        (area, released, tear_angle, flat)
    }
    // Thin hinge strip (front notch + back cut leaving ~6% of surface radius
    // uncut between them) tears early under the real eccentric axial+shear
    // reaction; a thick hinge (0.8 r front notch only) holds all the way to
    // notch closure (45 deg) where the closing notch's stop torque snaps it.
    let (area_thin, rel_thin, ang_thin, flat_thin) = run(0.97, 0.97);
    let (area_thick, rel_thick, ang_thick, flat_thick) = run(0.8, 0.0);
    assert!(
        area_thin < area_thick,
        "thin notch left {area_thin} m2, thick {area_thick} m2"
    );
    assert!(
        rel_thin < rel_thick,
        "thin hinge tore at tick {rel_thin}, thick at {rel_thick} (areas {area_thin} vs {area_thick})"
    );
    // The thick hinge holds through a larger lean before tearing (its
    // section modulus is a few times the thin one's; both then go over).
    assert!(
        ang_thick > ang_thin + 2.0,
        "thin hinge tore at {ang_thin:.1} deg, thick at {ang_thick:.1} deg"
    );
    assert!(
        flat_thin != u64::MAX && flat_thick != u64::MAX,
        "both went over past 80 degrees (thin {flat_thin}, thick {flat_thick})"
    );
}

#[test]
fn a_cut_invalidates_the_compound_cache() {
    let (mut w, _ada, t, tree, _east) = axehand();
    let root = down_directly(&mut w, &t, &tree);
    let total_before = w.solids.compound_cache[&root].total_mass;
    let branch = w.solids.bonds[0].branch;
    // Cut the branch piece in its own frame (as a blow's commit would leave
    // it: new cells, bumped revision), without a commit.
    let mut sol = w.solids.bodies[&branch].clone();
    let (lo, hi) = sol.bounds().expect("branch bounds");
    let applied = sol.apply(SolidCut::Plane {
        point: DVec3::new(0.0, 0.0, 0.5 * (lo.z + hi.z)),
        normal: DVec3::Z,
        kerf: 0.01,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(applied.changed, "the cut took wood out");
    w.solids.bodies.insert(branch, sol);
    assert!(
        !w.compound_cache_fresh(root),
        "the cut piece's revision moved: the cache must go stale"
    );
    w.refresh_compound_cache(root);
    assert!(w.compound_cache_fresh(root), "refreshed after the cut");
    let (total, centre) = recomputed(&w, root);
    let cache = &w.solids.compound_cache[&root];
    assert!(
        (cache.total_mass - total).abs() < 1e-12 * total && cache.total_mass < total_before,
        "cache after the cut {} vs recomputed {total} (before {total_before})",
        cache.total_mass
    );
    assert!(
        (cache.centre_root - centre).length() < 1e-12,
        "centre after the cut {:?} vs {centre:?}",
        cache.centre_root
    );
}

/// Wedge volume for a notch of `depth` (m) in a stem of `radius` (m): the
/// same segment integral the sim's notch sizing uses (duplicated here so
/// the test names no activity in code, LAWS 7).
fn notch_vol(radius: f64, depth: f64) -> f64 {
    let depth = depth.clamp(0.0, 2.0 * radius);
    if depth <= 0.0 {
        return 0.0;
    }
    let (r, a) = (radius, radius - depth);
    let chord = (r * r - a * a).max(0.0).sqrt();
    let segment = r * r * creeer_math::det::acos((a / r).clamp(-1.0, 1.0)) - a * chord;
    creeer_math::det::tan(std::f64::consts::FRAC_PI_4)
        * (2.0 / 3.0 * chord * chord * chord - a * segment)
}

#[test]
fn an_aim_on_drawn_branch_wood_reaches_the_branch() {
    // The server aim fallback judges any compound piece (root stem with its
    // compound-centre offset, or any branch piece in its own local frame)
    // against its true solid surface, even when merged hulls stand away from
    // that point — and still refuses points off every piece.
    let (mut w, ada, t, tree, _east) = axehand();
    let root = down_directly(&mut w, &t, &tree);
    wait(&mut w, ada, 360);
    let mut axe = w.carried(ada).expect("the axe in hand");
    let (branch, at_local) = w
        .solids
        .bonds
        .iter()
        .filter_map(|bond| {
            let solid = w.solids.bodies.get(&bond.branch)?;
            let mid = solid.pith[solid.pith.len() / 2];
            let (pos, turn) = w.piece_world_pose(bond.branch)?;
            let world = pos + turn * mid;
            let height = (world - w.ground_under(world)).dot(world.normalize());
            Some((bond.branch, mid, height))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(b, p, _)| (b, p))
        .expect("a reachable bonded branch");
    let (bpos, bturn) = w.piece_world_pose(branch).expect("branch pose");
    let axis_pt = bpos + bturn * at_local;
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let prefer = (me - axis_pt)
        .reject_from(axis_pt.normalize())
        .normalize_or(DVec3::X);
    super::trees_tests_d::stage_at(&mut w, ada, &mut axe, branch, at_local, prefer);
    let (bpos, bturn) = w.piece_world_pose(branch).expect("branch pose");
    let axis_pt = bpos + bturn * at_local;
    let at_branch = super::trees_tests_d::surface_point(&w, branch, axis_pt, axis_pt.normalize());
    let sidx = w.index(root).expect("compound body");
    let (c, q) = (
        w.world.bodies[sidx].structure.position[0],
        w.world.bodies[sidx].structure.orientation[0],
    );
    // Direct fallback proof on both root stem (shifted by compound centre)
    // and branch piece, plus rejection off every piece.
    let root_pith = w.solids.bodies[&root].pith.clone();
    let (rpos, rturn) = w.root_world_pose(root).expect("root pose");
    let root_axis = rpos + rturn * root_pith[root_pith.len() / 2];
    let at_root = super::trees_tests_d::surface_point(&w, root, root_axis, root_axis.normalize());
    assert!(
        w.on_compound_surface(root, c, q, at_root, 0.05),
        "compound fallback missed the root stem surface"
    );
    assert!(
        w.on_compound_surface(root, c, q, at_branch, 0.05),
        "compound fallback missed the branch piece surface"
    );
    let off = at_branch + at_branch.normalize() * 0.5;
    assert!(
        !w.on_compound_surface(root, c, q, off, 0.05),
        "compound fallback accepted a point off every piece"
    );
    // End-to-end `reached()` on the branch surface even when only the root
    // hull sits on the body (forcing the fallback path past the hull check).
    w.world.bodies[sidx].shapes.truncate(1);
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let reached = w.reached(ada, Some(root), at_branch, now);
    assert!(
        reached.is_ok(),
        "honest aim on drawn branch wood refused via fallback: {reached:?}"
    );
    assert!(
        w.reached(ada, Some(root), off, now).is_err(),
        "aim off the wood reached"
    );
}

#[test]
fn a_restood_compound_shows_no_velocity_kick() {
    // Rebuilding a compound's body (severance, load) re-stands it with the
    // rigid motion transferred and the solver history reset after the
    // velocity is set: in free flight (physics step alone, no wind) the next
    // tick's velocity change is gravity's alone, with no phantom-past kick.
    let (mut w, ada, t, tree, _east) = axehand();
    let root = down_directly(&mut w, &t, &tree);
    wait(&mut w, ada, 30);
    let idx = w.index(root).expect("compound body");
    if let Some(k) = (w.world.joints().iter()).position(|j| j.a.0 == idx && j.b.is_none()) {
        w.world.remove_joint(k);
    }
    w.trees.hinged.remove(&root);
    w.trees.hinged_pivots.remove(&root);
    w.trees.hinged_strength.remove(&root);
    let up = w.world.bodies[idx].structure.position[0].normalize();
    {
        let body = &mut w.world.bodies[idx];
        body.structure.position[0] += up * 150.0;
        body.structure.velocity[0] = up * 2.0;
        body.structure.angular_velocity[0] = up * 0.3;
        body.solver.reset_history(&body.structure);
        body.sleep.asleep = false;
    }
    let snap = w.compound_snapshot(root).expect("snapshot");
    assert!(w.rebuild_compound_body(root, snap), "rebuild stands");
    let v0 = w.world.bodies[idx].structure.velocity[0];
    let spin0 = w.world.bodies[idx].structure.angular_velocity[0];
    w.world.step();
    let s = &w.world.bodies[idx].structure;
    let g = w
        .world
        .planet
        .as_ref()
        .map_or(DVec3::ZERO, |p| p.acceleration(s.position[0]));
    let dv = s.velocity[0] - v0 - g * DT;
    let dspin = s.angular_velocity[0] - spin0;
    // Spin tolerance: torque-free precession of an asymmetric body is real
    // (ω = I⁻¹L as I rotates with the body): |Δω| ≈ ω²·DT·(ΔI/I) ≈
    // 0.09/60 × 0.3 ≈ 4.5e-4 for this stem (measured 4.3e-4 on the GS-9
    // born stem, whose inertia asymmetry differs from the old merged
    // extension's). The linear dv keeps the tight phantom-kick bound.
    assert!(
        dv.length() < 1e-4 && dspin.length() < 1e-3,
        "rebuild kicked the body: dv {dv:?} dspin {dspin:?} (v0 {v0:?})"
    );
}
