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
    // And placement resolves through contact to that same leaned, curved trunk: a crate put
    // down on the trunk's side is lifted clear of it by the same generic overlap rule as every
    // other solid body (clear_of_trunks is gone, GS-12) — it never ends inside the stem.
    let z = 5.0f64.min(grown.height * 0.6);
    let cl = grown.centreline_at(z);
    let r = grown.surface_radius(z);
    let dir = DVec3::new(cl.x, cl.y, 0.0).normalize_or(DVec3::X);
    let local_pt = cl + dir * (r + 0.02);
    let world_pt = t.base + leaned * local_pt;
    let root = w.rooted_of(t.id).expect("the rooted stem");
    let root_i = w.index(root).expect("there");
    let before = w.world.bodies.len();
    w.apply(&Command::Crate(world_pt), None).expect("placed");
    let crate_i = before;
    let inside = (w.world.touching(crate_i, 0.0).iter())
        .any(|t| t.other.is_some_and(|(j, _)| j == root_i) && t.gap < 0.0);
    assert!(!inside, "the crate is clear of the trunk");
}

#[test]
fn a_crate_cannot_be_put_down_inside_a_trunk() {
    // GS-12: placement overlap with a standing stem is refused by the same generic
    // solid-contact check as every other solid body (lift_clear reads the rooted compound's
    // shapes through the world's contacts); clear_of_trunks and its analytic trunk math are
    // deleted, so no tree-specific refusal is left in the placement path (trees about the
    // point materialise first, materialise_trees_about, so the contact check sees them).
    let mut w = world();
    let (t, grown) = a_bowed_tree(&w);
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let species = &forest.species[usize::from(t.species)];
    let leaned =
        creeer_sim::trees::spine::leaned_stem_turn(t.turn, t.seed, species.form.trunk_curve);
    let z = 0.5 * grown.height;
    let on_axis = t.base + leaned * grown.centreline_at(z);
    let before = w.world.bodies.len();
    w.apply(&Command::Crate(on_axis), None).expect("placed");
    let root = w
        .rooted_of(t.id)
        .expect("the rooted stem materialised by the placement");
    let root_i = w.index(root).expect("there");
    let crate_i = before;
    let inside = (w.world.touching(crate_i, 0.0).iter())
        .any(|t| t.other.is_some_and(|(j, _)| j == root_i) && t.gap < 0.0);
    assert!(!inside, "the crate is not inside the trunk");
    let centre = w.world.bodies[crate_i].structure.position[0];
    let up = (centre - t.base).dot(leaned * DVec3::Z);
    assert!(
        up > z + 0.5 || (centre - on_axis).length() > 0.5,
        "it came clear of the trunk"
    );
}
