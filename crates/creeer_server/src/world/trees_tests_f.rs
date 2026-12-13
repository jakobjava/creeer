//! Compound cache and hinge-load acceptance (split from `trees_tests_e` for
//! the 400-line rule): the severance cache matches recomputation and a cut
//! invalidates it; a thick hinge holds longer than a thin one.

use super::trees_tests::{axehand, wait};
use super::trees_tests_d::down_directly;
use super::*;
use creeer_math::glam::{DQuat, DVec2};
use creeer_sim::solid::{FaceSurface, SolidCut};
use creeer_sim::trees::Cut;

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
    for (pid, _rev, mass, centre_i, lo, hi, _supported) in &cache.pieces {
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
    fn run(depth_frac: f64) -> (f64, u64, f64, u64) {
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
            let pick = pool.iter().find(|cand| {
                if cand.species != 0 || !(0.20..0.28).contains(&cand.dbh) {
                    return false;
                }
                let grown = forest.grow(cand);
                let (east0, _) =
                    creeer_terrain::geology::deposits::tangent_frame(cand.base.normalize());
                let (mut s, mut ok) = (0.0, true);
                while s < grown.height {
                    let p = cand.base + east0 * s;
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
                ok
            });
            let t = *pick.expect("a spruce with a clear eastern fall corridor");
            let tree = forest.grow(&t);
            let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
            (w, ada, t, tree, east)
        };
        let r = tree.radius(0.7);
        let vol = notch_vol(r, depth_frac * r);
        let cut = Cut {
            z: 0.7,
            notches: vec![(0.0, vol)],
        };
        let forest = w.forest().expect("the packs have trees").clone();
        let species = &forest.species[usize::from(t.species)];
        let wood = species.wood.clone();
        let solid = super::spawn::standing_stem_solid(&tree, &wood, cut.z, Some(&cut));
        let pivot = tree.centreline_at(cut.z);
        let area = solid
            .slice_section(pivot, DVec3::Z)
            .map_or(0.0, |sec| sec.area);
        w.solids.standing.insert(t.id, solid);
        let leaned =
            creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
        let toward_local = leaned.conjugate() * east;
        let toward2 = DVec2::new(toward_local.x, toward_local.y).normalize();
        let pivot2 = pivot.truncate() + toward2 * (r * 0.3);
        w.go_over(t.id, (&t, &tree), &cut, Some((pivot2, toward2)));
        let stem = w.tree_parts()[0];
        let angle = |w: &ServerWorld| -> f64 {
            let i = w.index(stem).expect("stem body");
            let s = &w.world.bodies[i].structure;
            (s.orientation[0] * DVec3::Z)
                .angle_between(s.position[0].normalize())
                .to_degrees()
        };
        let (mut released, mut flat, mut tear_angle) = (u64::MAX, u64::MAX, 0.0f64);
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
    let (area_thin, rel_thin, ang_thin, flat_thin) = run(1.7);
    let (area_thick, rel_thick, ang_thick, flat_thick) = run(0.8);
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
