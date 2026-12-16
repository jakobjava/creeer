//! The skeleton's contracts (ADR-0046 addendum, one-tree-look): the promoted stem solid
//! stands on the skeleton centreline within the fluting/sag tolerance, and both sides of
//! a sever ring about the same stored pith axis.

use super::tests::forest;
use super::*;

#[test]
fn the_promoted_stem_solid_stands_on_the_skeleton_centreline() {
    // LAWS law 4, quantified: a stem solid promoted from the skeleton (`stem_solid_rings`,
    // the server's builder) has, at every ring height, the centreline's centroid and the
    // mean fluted section's area; and its round 20-gon surface never departs from the
    // rendered fluted surface by more than the flute amplitude (peak-to-mean at that
    // height) plus the polygon sag plus 1 mm. Above the flare the flute amplitude is 0 and
    // only the sag (0.4% of the radius at 20 sides) remains.
    use crate::solid::{SolidBase, SolidBody};
    let (forest, _) = forest();
    for species in &forest.species {
        for seed in [1u64, 7] {
            let tree = Tree::grow(species, seed, 0.3);
            let skel = tree.skeleton.as_ref().expect("grown");
            let (r_scale, h_scale) = super::skeleton::instance_scale(species, skel, 0.3);
            let rings = tree.stem_solid_rings(0.0, 3.2, DVec3::ZERO);
            let solid = SolidBody::from_base(
                SolidBase::CurvedStem {
                    rings,
                    sides: 20,
                    bark: true,
                    r#gen: crate::solid::STEM_GEN,
                },
                species.wood.clone(),
                tree.density,
                Some(DVec3::Z),
            );
            for ring in &tree.stem_rings {
                let z = ring.centre.z;
                if !(0.2..3.0).contains(&z) {
                    continue;
                }
                let section = solid
                    .slice_section(DVec3::new(0.0, 0.0, z), DVec3::Z)
                    .expect("a section");
                let expect_centre = tree.centreline_at(z).truncate();
                assert!(
                    (section.centroid - expect_centre).length() < 1e-6,
                    "{} seed {seed} z {z:.2}: centroid {} vs {}",
                    species.name,
                    section.centroid,
                    expect_centre
                );
                let expect_area = std::f64::consts::PI * ring.radius * ring.radius;
                assert!(
                    (section.area - expect_area).abs() < 1e-6 * expect_area,
                    "{} seed {seed} z {z:.2}: area {} vs {expect_area}",
                    species.name,
                    section.area
                );
                // Fluted rendered surface vs round solid surface at this height.
                let zb = z / h_scale;
                let node = skel.branches[0]
                    .nodes
                    .iter()
                    .min_by(|a, b| (a.along - zb).abs().total_cmp(&(b.along - zb).abs()))
                    .expect("trunk node");
                let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
                for k in 0..48 {
                    #[allow(clippy::cast_precision_loss)]
                    let theta = std::f64::consts::TAU * (k as f64 / 48.0);
                    let r = super::skeleton::flute_radius(
                        node.radius,
                        node.flare,
                        species.form.flute_depth,
                        theta,
                        &skel.lobes,
                    ) * r_scale;
                    lo = lo.min(r);
                    hi = hi.max(r);
                }
                let amp = hi - lo.max(0.0);
                let sag = ring.radius * 0.004; // 20-gon flat sag, sides=20 (solids.rs)
                assert!(
                    amp + sag + 0.001 >= 0.0,
                    "{}: tolerance bookkeeping",
                    species.name
                );
                for k in 0..48 {
                    #[allow(clippy::cast_precision_loss)]
                    let theta = std::f64::consts::TAU * (k as f64 / 48.0);
                    let r_render = super::skeleton::flute_radius(
                        node.radius,
                        node.flare,
                        species.form.flute_depth,
                        theta,
                        &skel.lobes,
                    ) * r_scale;
                    // The solid's polygon: vertices at the area-exact circumradius.
                    let n = 20.0f64;
                    let circum = (std::f64::consts::PI
                        / (0.5 * n * creeer_math::det::sin(std::f64::consts::TAU / n)))
                    .sqrt();
                    #[allow(clippy::cast_precision_loss)]
                    let phase =
                        theta.rem_euclid(std::f64::consts::TAU / n) - std::f64::consts::PI / n;
                    let r_solid =
                        ring.radius * circum * creeer_math::det::cos(std::f64::consts::PI / n)
                            / creeer_math::det::cos(phase);
                    let dev = (r_render - r_solid).abs();
                    assert!(
                        dev <= amp + sag + 0.001,
                        "{} seed {seed} z {z:.2} θ {theta:.2}: dev {dev:.4} > amp {amp:.4} + sag {sag:.4}",
                        species.name
                    );
                }
            }
        }
    }
}

#[test]
fn both_sides_of_a_cut_on_the_same_pith_axis() {
    // The stored pith axis is carried by every fragment (shifted only by its own recenter
    // translate, with its cells), so the sever plane's pith point is the same stem point
    // seen from either fragment — rings centred on it match across the cut. It also
    // survives the spec codec exactly, and a pre-pith payload derives it from the rings.
    use crate::solid::{FaceSurface, SolidBase, SolidBody, SolidCut};
    use creeer_math::codec::{Reader, Writer};
    let (forest, _) = forest();
    let spruce = &forest.species[0];
    let tree = Tree::grow(spruce, 5, 0.3);
    let rings = tree.stem_solid_rings(0.0, 6.0, DVec3::ZERO);
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: rings.clone(),
            sides: 20,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        spruce.wood.clone(),
        tree.density,
        Some(DVec3::Z),
    );
    solid.pith = tree.stem_pith_points(0.0, 6.0, DVec3::ZERO);
    assert_eq!(solid.pith.len(), rings.len());
    // Codec: the axis round-trips bit-exact.
    let mut w = Writer::new();
    w.put(&solid.spec());
    let bytes = w.finish();
    let decoded: crate::solid::codec::SolidSpec = Reader::new(&bytes).get().expect("spec");
    assert_eq!(SolidBody::from_spec(decoded).pith, solid.pith);
    // Pre-pith payload (empty axis, as a v18 save decodes): axis derived from rings.
    let mut old = solid.spec();
    old.pith.clear();
    let derived = SolidBody::from_spec(old).pith;
    assert_eq!(derived.len(), rings.len());
    for (d, r) in derived.iter().zip(&rings) {
        assert!(
            (d - r.center).length() < 1e-12,
            "derived pith on ring centres"
        );
    }
    // Sever at z = 3 and recenter each fragment as commit does.
    let sever_z = 3.0;
    solid.apply(SolidCut::Plane {
        point: DVec3::new(0.0, 0.0, sever_z),
        normal: DVec3::Z,
        kerf: 0.003,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    let mut frags = solid.components_with_law(None);
    assert_eq!(frags.len(), 2, "the plane severs the stem");
    let pith_at = |pts: &[DVec3], z: f64| -> DVec3 {
        for w in pts.windows(2) {
            if z >= w[0].z && z <= w[1].z {
                let t = (z - w[0].z) / (w[1].z - w[0].z).max(1e-12);
                return w[0].lerp(w[1], t);
            }
        }
        if z < pts[0].z {
            pts[0]
        } else {
            pts[pts.len() - 1]
        }
    };
    let mut world_piths = Vec::new();
    for frag in &mut frags {
        // Recenter shifts cells and pith by -centroid (the commit's pose compensation).
        let centroid = frag.recenter();
        let total = -centroid;
        // The sever plane in this fragment's frame, its pith point there, back in the
        // original stem frame (undo the recenter shift).
        let body_point = pith_at(&frag.pith, sever_z + total.z);
        let original = body_point - total;
        assert!(
            (original.z - sever_z).abs() < 1e-9,
            "pith at the sever height: {original}"
        );
        world_piths.push(original);
    }
    assert!(
        (world_piths[0] - world_piths[1]).length() < 1e-9,
        "both sides centre on the same pith: {} vs {}",
        world_piths[0],
        world_piths[1]
    );
    // And it is the grown tree's pith there (centreline + lean eccentricity), off-axis.
    let grown = tree.stem_pith_points(0.0, 6.0, DVec3::ZERO);
    let expect = pith_at(&grown, sever_z);
    assert!(
        (world_piths[0] - expect).length() < 1e-9,
        "the sever rings about the grown pith: {} vs {expect}",
        world_piths[0]
    );
}

#[test]
fn above_split_boughs_base_on_their_own_leader() {
    // REVIEW-4 #4: `bough_base` picked a leader by |sin Δazimuth|, which ties at Δ=0 and
    // Δ=π — leaders sit π apart ± jitter, so a band of above-split boughs based on the
    // opposite leader (metres off, mass record base wrong). The choice must be by signed
    // azimuth difference: the base's leader is the azimuth-nearest one.
    let (forest, _) = forest();
    let dist_seg = |p: DVec3, a: DVec3, b: DVec3| -> f64 {
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-30)).clamp(0.0, 1.0);
        (p - (a + ab * t)).length()
    };
    let mut checked = 0usize;
    let mut wrong = 0usize;
    for species in &forest.species {
        if species.form.crown_split >= 0.94 {
            continue;
        }
        for seed in 0..40u64 {
            let skel = super::skeleton::grow(species, seed * 7919 + 13, species.dbh.0 + 0.3);
            let trunk_top = skel
                .branches
                .first()
                .and_then(|t| t.nodes.last())
                .map_or(0.0, |n| n.pos.z);
            let leaders: Vec<&super::skeleton::BranchData> = skel
                .branches
                .iter()
                .skip(1)
                .filter(|l| l.order == 0)
                .collect();
            if leaders.len() < 2 {
                continue;
            }
            assert_eq!(leaders.len(), skel.leader_azimuths.len());
            for rec in &skel.records {
                if rec.node_z <= trunk_top {
                    continue;
                }
                checked += 1;
                // The leader the base actually sits on.
                let (_, on_az) = leaders
                    .iter()
                    .enumerate()
                    .map(|(li, l)| {
                        let d = l
                            .nodes
                            .windows(2)
                            .map(|w| dist_seg(rec.base, w[0].pos, w[1].pos))
                            .fold(f64::INFINITY, f64::min);
                        (d, skel.leader_azimuths[li])
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .expect("leaders");
                let branch_az =
                    creeer_math::det::atan2(rec.tip.y - rec.base.y, rec.tip.x - rec.base.x);
                let diff = (branch_az - on_az)
                    .rem_euclid(2.0 * std::f64::consts::PI)
                    .min(
                        2.0 * std::f64::consts::PI
                            - (branch_az - on_az).rem_euclid(2.0 * std::f64::consts::PI),
                    );
                // The base's leader must be the azimuth-nearest: signed difference to it
                // at most half the widest leader gap (π + 0.38 jitter) plus spread.
                if diff > std::f64::consts::FRAC_PI_2 + 0.25 {
                    wrong += 1;
                }
            }
        }
    }
    assert!(checked > 50, "above-split boughs checked: {checked}");
    assert_eq!(
        wrong, 0,
        "{wrong} of {checked} above-split boughs based on the wrong leader"
    );
}

#[test]
fn leader_counts_match_the_packs_band_counts() {
    // Bit-identical encoding of the old gnarl/band rule: the pack's leader_count
    // (band 0, band >= 1) must reproduce today's counts at every size.
    let (forest, _) = forest();
    let by_name = |n: &str| {
        forest
            .species
            .iter()
            .find(|s| s.name == n)
            .expect("shipped species")
    };
    // Birch (gnarl 0.35) straddles the band threshold at dbh 0.266 m
    // (0.14 + 0.30 * (0.56 - 0.14)): 2 leaders below it, 3 above.
    let birch = by_name("birch");
    assert_eq!(
        super::skeleton::grow(birch, 42, 0.20).leader_azimuths.len(),
        2,
        "birch at 0.20 m"
    );
    assert_eq!(
        super::skeleton::grow(birch, 42, 0.40).leader_azimuths.len(),
        3,
        "birch at 0.40 m"
    );
    // Pine (gnarl 0.55) took 3 at every size under the old rule: (3, 3) now.
    let pine = by_name("pine");
    for dbh in [0.20, 0.40] {
        assert_eq!(
            super::skeleton::grow(pine, 42, dbh).leader_azimuths.len(),
            3,
            "pine at {dbh} m"
        );
    }
    // Spruce (crown_split 1.0) never splits: the early return at every size, so
    // no leaders and the three vertical trunk anchors at the top, first in `anchors`.
    // Oak (gnarl 0.80) likewise took 3 at every size: (3, 3).
    let oak = by_name("oak");
    for dbh in [0.30, 0.60] {
        assert_eq!(
            super::skeleton::grow(oak, 42, dbh).leader_azimuths.len(),
            3,
            "oak at {dbh} m"
        );
    }
    let spruce = by_name("spruce");
    for dbh in [0.16, 0.40, 0.72] {
        let skel = super::skeleton::grow(spruce, 42, dbh);
        assert!(
            skel.leader_azimuths.is_empty() && skel.leader_anchors == 0,
            "spruce at {dbh} m has no leaders"
        );
        let trunk = &skel.anchors[..3];
        assert!(
            trunk.iter().all(|a| a.dir == DVec3::Z),
            "spruce at {dbh} m: three vertical trunk anchors"
        );
        assert!(
            trunk[0].pos.z > 0.89 * skel.height
                && trunk[0].pos.z < trunk[1].pos.z
                && trunk[1].pos.z < trunk[2].pos.z,
            "spruce at {dbh} m: trunk anchors climb the top"
        );
    }
}
