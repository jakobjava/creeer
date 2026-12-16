//! Trunk collision follows the curved trunk (REVIEW-4 #2): round segments stand on the
//! skeleton centreline and clearance measures to it.

use super::tests::world;
use super::*;
use creeer_sim::trees::{Standing, Tree};

/// A strongly bowed standing tree near the spawn: (standing, grown, bow at mid-height).
fn a_bowed_tree(w: &ServerWorld) -> (Standing, Tree) {
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let spawn = w.spawn();
    let mut best: Option<(f64, Standing, Tree)> = None;
    for cell in forest.cells_near(spawn, 60.0) {
        for t in forest.in_cell(&w.terrain, cell) {
            let grown = forest.grow(&t);
            let bow = grown.bow.length();
            if best.as_ref().is_none_or(|(b, _, _)| bow > *b) {
                best = Some((bow, t, grown));
            }
        }
    }
    let (bow, t, grown) = best.expect("a bowed tree");
    assert!(bow > 0.15, "a tree bowed enough to tell: {bow}");
    (t, grown)
}

#[test]
fn trunk_collision_follows_the_curved_trunk() {
    // LIVE law 4 (GS-9): the rooted stem a player collides with stands on the drawn
    // (skeleton) centreline in the leaned frame, not the straight reference stem —
    // at mid-height the drawn trunk is bowed decimetres aside of that axis. There
    // are no trunk statics any more: the stem piece itself is the collision.
    let mut w = world();
    let ada = w.avatar_of("ada");
    let (t, grown) = a_bowed_tree(&w);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(t.base.normalize());
    super::trees_tests::stand(&mut w, ada, &t, east, 2.0);
    let root = w.rooted_of(t.id).expect("the rooted stem");
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let species = &forest.species[usize::from(t.species)];
    let leaned =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let stem = w.solids.bodies[&root].clone();
    let mid = grown.height * 0.5;
    let centre_pt = grown.centreline_at(mid);
    let dir = centre_pt.reject_from(DVec3::Z).normalize_or(DVec3::X);
    let origin = centre_pt + dir * (grown.surface_radius(mid) + 1.0);
    let hit = stem
        .raycast(origin, -dir, 3.0)
        .expect("the rooted stem's bowed surface");
    let expect = centre_pt + dir * grown.surface_radius(mid);
    assert!(
        (hit.point - expect).length() < 0.05,
        "surface at mid-height {} vs drawn centreline surface {}",
        hit.point,
        expect
    );
    // And the placement clearance measures to that same leaned, curved trunk.
    let z = 5.0f64.min(grown.height * 0.6);
    let cl = grown.centreline_at(z);
    let r = grown.surface_radius(z);
    let dir = DVec3::new(cl.x, cl.y, 0.0).normalize_or(DVec3::X);
    let local_pt = cl + dir * (r + 0.02);
    let world_pt = t.base + leaned * local_pt;
    assert!(
        w.clear_of_trunks(world_pt, 0.05).is_err(),
        "a point on the bowed trunk's side is refused (clear of the trunk)"
    );
}
