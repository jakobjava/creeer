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

/// Per-species band for the stem solid's mass over the analytic `stem_exact` integral
/// (measured values and first-principles reasons in
/// `born_stem_solid_carries_the_analytic_mass_within_its_stated_band`).
fn stem_ratio_band(name: &str) -> (f64, f64) {
    match name {
        "spruce" => (0.97, 1.10),
        "pine" => (0.95, 1.08),
        "birch" => (0.95, 1.07),
        "oak" => (0.96, 1.23),
        other => panic!("measure a stem ratio band for new species {other} (ADR-0071 addendum)"),
    }
}

/// Per-species band for the branch radius solve factor (measured values and reasons in
/// `born_branch_solids_carry_allocated_wood_and_drawn_taper`).
fn branch_factor_band(name: &str) -> (f64, f64) {
    match name {
        "spruce" => (0.91, 1.87),
        "pine" => (0.96, 1.85),
        "birch" => (0.62, 1.02),
        "oak" => (0.68, 0.96),
        other => panic!("measure a branch factor band for new species {other} (ADR-0071 addendum)"),
    }
}

#[test]
fn born_branch_solids_carry_allocated_wood_and_drawn_taper() {
    // Factor band, from first principles: the constructor scales every drawn tube radius
    // by one factor so frustum volume x density equals the branch's allocated wood
    // (its Repola share, `grow.rs`). The factor is sqrt(allocation / drawn tube volume):
    // it measures how far the archetype tube radii and the allometric allocation disagree
    // in the shipped data, nothing else. Measured 2026-12-15 (GS-1) on today's skeleton,
    // every shipped species x 9 dbh sizes across its range x both archetypes (seeds 8, 9):
    // spruce [0.939, 1.813], pine [0.995, 1.791], birch [0.636, 0.983], oak [0.703, 0.929]
    // (tube/allocation = 1/factor^2: global [0.30, 2.47]). The bands above widen those
    // extremes by 3% outward (rounded to 2dp) for dbh between grid nodes, where the
    // factor varies smoothly (allocation and tube volume both scale smoothly with dbh).
    // The solve arithmetic itself is exact: mass and taper errors measured <= 2e-14 and
    // <= 4e-16 relative over the same sweep, far inside the 1e-9 asserts below, so the
    // band pins the data disagreement, not numerics.
    let (forest, _) = forest();
    for species in &forest.species {
        let (f_lo, f_hi) = branch_factor_band(&species.name);
        for k in 0..=8usize {
            #[allow(clippy::cast_precision_loss)]
            let dbh = species.dbh.0 + (species.dbh.1 - species.dbh.0) * (k as f64) / 8.0;
            for seed in [8u64, 9u64] {
                let tree = Tree::grow(species, seed, dbh);
                let skel = tree.skeleton.as_ref().expect("grown skeleton");
                let (rs, hs) = super::skeleton::instance_scale(species, skel, tree.dbh);
                let tubes: Vec<_> = skel.branches.iter().filter(|b| b.order == 2).collect();
                let d = dbh * 100.0;
                let alloc_wood = species.branch_mass.of(d, tree.height) * species.fresh;
                let alloc_fol = species.foliage_mass.of(d, tree.height) * species.fresh;
                let (mut sum_solid, mut sum_wood, mut sum_fol) = (0.0, 0.0, 0.0);
                let mut flat = 0usize;
                for (node_i, node) in tree.nodes.iter().enumerate() {
                    for (b, branch) in node.branches.iter().enumerate() {
                        // The drawn tube this record rides on (same lookup the constructor
                        // makes): order-2 tubes in record order, chord fallback.
                        let tube = tubes.get(flat).filter(|t| t.nodes.len() >= 2);
                        let (pts, drawn_r): (Vec<DVec3>, Vec<f64>) = match tube {
                            Some(t) => (
                                t.nodes
                                    .iter()
                                    .map(|n| DVec3::new(n.pos.x * rs, n.pos.y * rs, n.pos.z * hs))
                                    .collect(),
                                t.nodes.iter().map(|n| n.radius * rs).collect(),
                            ),
                            None => {
                                let base_pt = tree.centreline_at(node.z);
                                (
                                    vec![base_pt, base_pt + branch.direction() * branch.length],
                                    vec![
                                        branch.radius.max(0.012),
                                        (0.22 * branch.radius).max(0.005),
                                    ],
                                )
                            }
                        };
                        // Record/tube pairing: the tube's first scaled node is the mass
                        // record's base (the flat index GS-6 node bonds will rely on).
                        if tube.is_some() {
                            let rec = &skel.records[flat];
                            let rec_base =
                                DVec3::new(rec.base.x * rs, rec.base.y * rs, rec.base.z * hs);
                            assert!(
                                (pts[0] - rec_base).length() < 1e-9,
                                "{} branch {node_i}/{b}: tube base {} vs record base {rec_base}",
                                species.name,
                                pts[0]
                            );
                        }
                        let (solid, base, turn, base_radius) = tree
                            .branch_solid(species, node_i, b, &species.wood)
                            .unwrap_or_else(|| {
                                panic!("{} branch {node_i}/{b}: no branch solid", species.name)
                            });
                        sum_solid += solid.mass();
                        sum_wood += branch.wood;
                        sum_fol += branch.foliage;
                        // Mass: the allocated fresh wood, exactly (the radius solve).
                        let mass = solid.mass();
                        assert!(
                            (mass - branch.wood).abs() < 1e-9 * branch.wood.max(1e-9),
                            "{} branch {node_i}/{b}: solid {mass} kg vs allocated {} kg",
                            species.name,
                            branch.wood
                        );
                        let factor = base_radius / drawn_r[0];
                        assert!(
                            (f_lo..=f_hi).contains(&factor),
                            "{} branch {node_i}/{b}: radius factor {factor} outside [{f_lo}, {f_hi}]",
                            species.name
                        );
                        let rings = recipe_rings(&solid);
                        assert!(rings.len() >= 2, "branch {node_i}/{b} needs a tube");
                        for w in rings.windows(2) {
                            assert!(
                                w[1].center.z > w[0].center.z,
                                "branch {node_i}/{b} rings must rise along its local axis"
                            );
                        }
                        assert!(
                            (base_radius - rings[0].radius).abs() < 1e-12,
                            "reported base radius must be the first ring's"
                        );
                        // Taper preserved at every ring: each solid ring sits on a drawn
                        // node (rigid turn) at exactly `factor` times its drawn radius.
                        for ring in &rings {
                            let world_pt = base + turn * ring.center;
                            let mut best = f64::MAX;
                            let mut best_r = 0.0;
                            for (p, r) in pts.iter().zip(&drawn_r) {
                                let dd = (*p - world_pt).length();
                                if dd < best {
                                    best = dd;
                                    best_r = *r;
                                }
                            }
                            assert!(
                                best < 1e-9,
                                "{} branch {node_i}/{b}: ring off every drawn node by {best} m",
                                species.name
                            );
                            let rr = ring.radius / best_r;
                            assert!(
                                (rr - factor).abs() <= 1e-9 * factor,
                                "{} branch {node_i}/{b}: ring taper ratio {rr} vs factor {factor}",
                                species.name
                            );
                        }
                        // Length preserved: the pith polyline is the drawn arc (rigid transform).
                        let arc: f64 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                        let pith_arc: f64 =
                            solid.pith.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                        assert!(
                            (pith_arc - arc).abs() < 1e-6 * arc.max(1e-9),
                            "{} branch {node_i}/{b}: arc {pith_arc} vs drawn {arc}",
                            species.name
                        );
                        // The base point is the drawn tube's first scaled node.
                        let drawn_base = pts[0];
                        assert!(
                            (base - drawn_base).length() < 1e-9,
                            "{} branch {node_i}/{b}: base {base} vs drawn {drawn_base}",
                            species.name
                        );
                        flat += 1;
                    }
                }
                // Ledgers: solids sum to the records, records sum to the allocation.
                assert!(
                    (sum_solid - sum_wood).abs() < 1e-9 * sum_wood.max(1e-9),
                    "{}: branch solids {sum_solid} kg vs records {sum_wood} kg",
                    species.name
                );
                assert!(
                    (sum_wood - alloc_wood).abs() < 1e-9 * alloc_wood.max(1e-9),
                    "{}: branch wood records {sum_wood} kg vs allocation {alloc_wood} kg",
                    species.name
                );
                assert!(
                    (sum_fol - alloc_fol).abs() < 1e-9 * alloc_fol.max(1e-9),
                    "{}: foliage records {sum_fol} kg vs allocation {alloc_fol} kg",
                    species.name
                );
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
        vol += PI
            * h
            * (w[0].radius * w[0].radius + w[0].radius * w[1].radius + w[1].radius * w[1].radius)
            / 3.0;
    }
    let mass = solid.mass();
    assert!(
        (mass - vol * tree.density).abs() < 1e-9 * mass,
        "stem solid mass {mass} vs frustum sum {}",
        vol * tree.density
    );
    assert_eq!(solid.pith.len(), rings.len(), "pith aligned with rings");
}

#[test]
fn born_stem_solid_carries_the_analytic_mass_within_its_stated_band() {
    // Band, from first principles. The solid's mass is the frustum sum over rings at
    // `surface_radius(z)` (the skeleton's mean fluted radius, root flare included,
    // area-exact polygons; pinned ring-by-ring by the test above). The oracle
    // `stem_exact` integrates a different profile: the flareless power taper with
    // r(1.3 m) = dbh/2. So ratio != 1 by data (which profile the drawn trunk carries),
    // not by arithmetic, and the band states each species' measured distance between
    // the two profiles. Measured 2026-12-15 (GS-1) on today's skeleton, every shipped
    // species x 9 dbh sizes x both archetypes (seeds 8, 9), spans (0, H) full birth,
    // (0.6, H) fall extension and (0.3H, 0.7H) mid piece:
    //   spruce [0.991, 1.077], pine [0.972, 1.062], birch [0.968, 1.046], oak [0.984, 1.210].
    // Above the flare zone (2 m..H) every species reads [0.968, 1.011]: that residue is
    // the skeleton mean-radius measure against the power taper. The full-span excess
    // over 1 is the drawn root collar the oracle omits: worst case oak dbh 0.90 m,
    // span 0..2 m reads 2.00 (surface_radius(0) = 0.890 m vs analytic 0.470 m;
    // root_flare 1.78 over flare_height 1.95 m) and carries 97% of the full-span
    // excess, while 2 m..H reads 1.009. Law 4: the solid carries the drawn collar.
    // Ring-grid discretisation is not in the band: solid mass vs a 1 cm-step integral
    // of the same profile deviated at most 4.1e-4 relative over the sweep. Bands are
    // the measured extremes widened 0.02 absolute (>40x that deviation, for dbh
    // between grid nodes), rounded outward to 2dp in `stem_ratio_band`.
    // Tip rings: radius is floored at 0.008 m where surface_radius falls below it (the
    // frustum must close); there the floored value is asserted exactly, and the 1%
    // criterion applies where the surface radius is unfloored (by construction the
    // ring radius equals it exactly).
    let (forest, _) = forest();
    for species in &forest.species {
        let (lo, hi) = stem_ratio_band(&species.name);
        for k in 0..=8usize {
            #[allow(clippy::cast_precision_loss)]
            let dbh = species.dbh.0 + (species.dbh.1 - species.dbh.0) * (k as f64) / 8.0;
            for seed in [8u64, 9u64] {
                let tree = Tree::grow(species, seed, dbh);
                let h = tree.height;
                for (from, to) in [(0.0, h), (0.6, h), (0.3 * h, 0.7 * h)] {
                    let solid = tree.stem_solid(from, to, &species.wood);
                    let (exact, _) = tree.stem_exact(from, to);
                    let ratio = solid.mass() / exact;
                    assert!(
                        (lo..=hi).contains(&ratio),
                        "{} dbh {dbh:.2} seed {seed} span {from:.1}..{to:.1}: \
                         solid/exact {ratio:.4} outside [{lo}, {hi}]",
                        species.name
                    );
                    let rings = recipe_rings(&solid);
                    assert_eq!(
                        solid.pith.len(),
                        rings.len(),
                        "{} span {from:.1}..{to:.1}: pith not ring-aligned",
                        species.name
                    );
                    for ring in &rings {
                        let z = ring.center.z;
                        let sr = tree.surface_radius(z);
                        assert!(
                            (ring.radius - sr.max(0.008)).abs() < 1e-12,
                            "{} span {from:.1}..{to:.1} ring at {z}: radius {} \
                             vs surface_radius {sr} (floored)",
                            species.name,
                            ring.radius
                        );
                        if sr >= 0.008 {
                            assert!(
                                (ring.radius - sr).abs() <= 0.01 * sr,
                                "{} span {from:.1}..{to:.1} ring at {z}: radius {} \
                                 more than 1% off surface_radius {sr}",
                                species.name,
                                ring.radius
                            );
                        }
                    }
                }
            }
        }
    }
}
