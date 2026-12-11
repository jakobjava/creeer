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
    // LIVE law 4: the round segments a player collides with stand on the drawn (skeleton)
    // centreline, not the straight reference stem — at mid-height the drawn trunk is
    // bowed decimetres aside of the axis a stem_only segment would centre on. (The
    // failing-tests cylinders replace g3's square boxes, same centreline gate below.)
    let w = world();
    let (t, grown) = a_bowed_tree(&w);
    let forest = Arc::clone(w.forest().expect("the packs have trees"));
    let cut_zs = std::collections::BTreeMap::new();
    let shapes = super::trees::trunk_shapes(&forest, [&t].into_iter(), &cut_zs);
    assert!(!shapes.is_empty());
    let mid = grown.height * 0.5;
    let (centre, local) = shapes
        .iter()
        .filter_map(|s| match s {
            creeer_physics::world::shape::StaticShape::Cylinder { center, .. } => {
                let local = t.turn.conjugate() * (center - t.base);
                Some((center, local))
            }
            _ => None,
        })
        .min_by(|a, b| (a.1.z - mid).abs().total_cmp(&(b.1.z - mid).abs()))
        .expect("a trunk segment");
    let _ = centre;
    let expect = grown.centreline_at(local.z);
    assert!(
        (local.truncate() - expect.truncate()).length() < 0.05,
        "segment at z {:.2} centred {} vs centreline {}",
        local.z,
        local.truncate(),
        expect.truncate()
    );
    // And the clearance check measures to that same curved trunk.
    let z = 5.0f64.min(grown.height * 0.6);
    let cl = grown.centreline_at(z);
    let r = grown.surface_radius(z);
    let dir = DVec3::new(cl.x, cl.y, 0.0).normalize_or(DVec3::X);
    let local_pt = cl + dir * (r + 0.05);
    let world_pt = t.base + t.turn * local_pt;
    assert!(
        w.clear_of_trunks(world_pt, 0.05).is_err(),
        "a point on the bowed trunk's side is refused (clear of the trunk)"
    );
}
