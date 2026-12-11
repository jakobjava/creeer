//! Born-solid constructors for a felled tree (W3-7): the stem and branch solids a fall
//! spawns carry the allocated wood mass exactly, on the drawn skeleton geometry (centreline,
//! taper ratios and branch arc), so a blow on a fallen crown is an ordinary cut on an
//! ordinary solid and the mass ledger closes by construction.

use super::tests::forest;
use super::*;
use crate::solid::{Shape, SolidBase};
use std::f64::consts::PI;

fn recipe_rings(solid: &crate::solid::SolidBody) -> Vec<crate::solid::StemRing> {
    match &solid.shape {
        Shape::Recipe(SolidBase::CurvedStem { rings, .. }) => rings.clone(),
        other => panic!("expected a stem recipe, got {other:?}"),
    }
}

#[test]
fn born_branch_solids_carry_allocated_wood_and_drawn_taper() {
    let (forest, _) = forest();
    for species in [&forest.species[0], &forest.species[2]] {
        let tree = Tree::grow(species, 9, 0.25);
        let skel = tree.skeleton.as_ref().expect("grown skeleton");
        let (rs, hs) = super::skeleton::instance_scale(species, skel, tree.dbh);
        let tubes: Vec<_> = skel.branches.iter().filter(|b| b.order == 2).collect();
        let mut flat = 0usize;
        for (k, node) in tree.nodes.iter().enumerate() {
            for (b, branch) in node.branches.iter().enumerate() {
                let (solid, base, turn, base_radius) = tree
                    .branch_solid(species, k, b, &species.wood)
                    .expect("a branch solid");
                // Mass: the allocated fresh wood, exactly (the radius solve).
                let mass = solid.mass();
                assert!(
                    (mass - branch.wood).abs() < 1e-9 * branch.wood.max(1e-9),
                    "{} branch {k}/{b}: solid {mass} kg vs allocated {} kg",
                    species.name,
                    branch.wood
                );
                let rings = recipe_rings(&solid);
                assert!(rings.len() >= 2, "branch {k}/{b} needs a tube");
                for w in rings.windows(2) {
                    assert!(
                        w[1].center.z > w[0].center.z,
                        "branch {k}/{b} rings must rise along its local axis"
                    );
                }
                assert!(
                    (base_radius - rings[0].radius).abs() < 1e-12,
                    "reported base radius must be the first ring's"
                );
                let tube = tubes[flat];
                // Taper preserved: uniform radius solve keeps the drawn tip/base ratio.
                let drawn_ratio = tube.nodes.last().expect("nodes").radius
                    / tube.nodes.first().expect("nodes").radius;
                let solid_ratio = rings.last().expect("rings").radius / rings[0].radius;
                assert!(
                    (solid_ratio - drawn_ratio).abs() < 1e-9 * drawn_ratio.max(1e-9),
                    "{} branch {k}/{b}: taper {solid_ratio} vs drawn {drawn_ratio}",
                    species.name
                );
                // Length preserved: the local axis span is the chord projection of the
                // drawn tube, and the pith polyline is the drawn arc (rigid transform).
                let pts: Vec<DVec3> = tube
                    .nodes
                    .iter()
                    .map(|n| DVec3::new(n.pos.x * rs, n.pos.y * rs, n.pos.z * hs))
                    .collect();
                let arc: f64 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                let pith_arc: f64 = solid
                    .pith
                    .windows(2)
                    .map(|w| (w[1] - w[0]).length())
                    .sum();
                assert!(
                    (pith_arc - arc).abs() < 1e-6 * arc.max(1e-9),
                    "{} branch {k}/{b}: arc {pith_arc} vs drawn {arc}",
                    species.name
                );
                // The base point is the drawn tube's first scaled node.
                let drawn_base = pts[0];
                assert!(
                    (base - drawn_base).length() < 1e-9,
                    "{} branch {k}/{b}: base {base} vs drawn {drawn_base}",
                    species.name
                );
                let _ = turn;
                flat += 1;
            }
        }
    }
}

#[test]
fn born_stem_solid_rings_follow_the_drawn_centreline_at_most_0_6m_apart() {
    let (forest, _) = forest();
    let species = &forest.species[0];
    let tree = Tree::grow(species, 9, 0.25);
    let solid = tree.stem_solid(0.6, tree.height, &species.wood);
    let rings = recipe_rings(&solid);
    assert!(rings.len() >= 2);
    for w in rings.windows(2) {
        assert!(
            w[1].center.z - w[0].center.z <= 0.6 + 1e-9,
            "ring spacing {} m at z {}",
            w[1].center.z - w[0].center.z,
            w[0].center.z
        );
        assert!(w[1].center.z > w[0].center.z);
    }
    // Radii and centres are the skeleton's own (the drawn trunk), and the mass is the
    // frustum sum of those rings (area-exact polygons, `cell_frustum`).
    let mut vol = 0.0;
    for w in rings.windows(2) {
        let z = w[0].center.z;
        let expect = tree.centreline_at(z);
        assert!(
            (w[0].center - expect).length() < 1e-9,
            "ring centre at {z} off the centreline"
        );
        assert!(
            (w[0].radius - tree.surface_radius(z).max(0.008)).abs() < 1e-12,
            "ring radius at {z} off the surface radius"
        );
        let h = w[1].center.z - w[0].center.z;
        vol += PI * h * (w[0].radius * w[0].radius + w[0].radius * w[1].radius + w[1].radius * w[1].radius) / 3.0;
    }
    let mass = solid.mass();
    assert!(
        (mass - vol * tree.density).abs() < 1e-9 * mass,
        "stem solid mass {mass} vs frustum sum {}",
        vol * tree.density
    );
    assert_eq!(solid.pith.len(), rings.len(), "pith aligned with rings");
}
