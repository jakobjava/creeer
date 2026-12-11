use super::*;
use crate::tree_mesh::{CrownProfile, SkeletonData, TreeSpec, build_variants};
use crate::vertex::Grain;

fn sample_spec(profile: CrownProfile, leaf_grain: Grain) -> TreeSpec {
    TreeSpec {
        profile,
        flute_depth: 0.36,
        leaf_grain,
        leaf_density: 1.0,
        bark_token: 3,
        marks_token: None,
        leaves_token: 7,
    }
}

/// A hand-built skeleton (the sim's generator owns real ones): a buried tapered trunk
/// with lobes and a crown of anchors, enough for the LOD/grain assertions below.
fn sample_skeleton(seed: u64) -> SkeletonData {
    use crate::tree_mesh::{AnchorData, BranchData, LobeData, NodeData};
    let mut rng = Rng::new(seed);
    let nodes: Vec<NodeData> = (0..15)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let y = -0.45 + (k as f32) * 0.75;
            NodeData {
                pos: Vec3::new(0.02 * y.sin(), y, 0.0),
                radius: (0.16 * (1.0 - y / 12.0).max(0.05)).max(0.015),
                flare: if y < 1.5 { (1.5 - y) * 0.4 } else { 0.0 },
                ao: 0.8,
                along: y,
            }
        })
        .collect();
    let anchors: Vec<AnchorData> = (0..120)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let y = 4.0 + (k as f32) * 0.055;
            AnchorData {
                pos: Vec3::new(rng.signed() * 1.5, y, rng.signed() * 1.5),
                dir: Vec3::Y,
                size: 0.95,
                seed: rng.unit(),
            }
        })
        .collect();
    SkeletonData {
        ref_dbh: 0.3,
        ref_height: 11.0,
        crown_base: 3.5,
        crown_center: Vec3::new(0.0, 7.0, 0.0),
        crown_radius: 2.5,
        lobes: (0..3)
            .map(|k| LobeData {
                #[allow(clippy::cast_precision_loss)]
                angle: (k as f32) * 2.1,
                strength: 1.0,
                width: 0.4,
            })
            .collect(),
        branches: vec![BranchData {
            nodes,
            order: 0,
            tone: 0.5,
        }],
        anchors,
    }
}

#[test]
fn procedural_tree_variants_have_seamless_outward_wood_and_decreasing_lod_tris() {
    for (profile, grain) in [
        (CrownProfile::Cone, Grain::LeafNeedleSpray),
        (CrownProfile::Paraboloid, Grain::LeafNeedleTuft),
        (CrownProfile::Ellipsoid, Grain::LeafBroad),
        (CrownProfile::Ellipsoid, Grain::LeafLobed),
    ] {
        let items: Vec<(u64, SkeletonData)> = (0..6u64)
            .map(|v| (12345 + v, sample_skeleton(999 + v)))
            .collect();
        let variants = build_variants(&sample_spec(profile, grain), &items);
        assert_eq!(variants.len(), crate::tree_mesh::TREE_VARIANTS);
        for v in &variants {
            // LOD triangle count decreases monotonically across LOD0 -> LOD1 -> LOD2.
            assert!(v.wood[0].indices.len() > v.wood[1].indices.len());
            assert!(v.wood[1].indices.len() > v.wood[2].indices.len());
            assert!(v.foliage[0].indices.len() > v.foliage[1].indices.len());
            assert!(v.foliage[1].indices.len() >= v.foliage[2].indices.len());
            // Every wood vertex uses TreeBark (never wood_cut caps!) and unit normals.
            let min_y = v.wood[0]
                .vertices
                .iter()
                .map(|vt| vt.position[1])
                .fold(f32::MAX, f32::min);
            assert!(
                min_y < -0.25,
                "root base must bury into sloped ground: {min_y}"
            );
            for vt in &v.wood[0].vertices {
                let n = Vec3::from(vt.normal);
                assert!((n.length() - 1.0).abs() < 1e-2, "unit normal {n}");
                assert_eq!((vt.detail >> 8) & 0xff, Grain::TreeBark as u32);
                assert_eq!(
                    vt.material & 0xffff,
                    3,
                    "no wood_cut ring token inside trunk"
                );
            }
            // Check CCW outward winding on trunk triangles.
            let mut outward = 0usize;
            let total = v.wood[0].indices.len() / 3;
            for tri in v.wood[0].indices.as_chunks::<3>().0 {
                let a = Vec3::from(v.wood[0].vertices[tri[0] as usize].position);
                let b = Vec3::from(v.wood[0].vertices[tri[1] as usize].position);
                let c = Vec3::from(v.wood[0].vertices[tri[2] as usize].position);
                let fnm = (b - a).cross(c - a);
                let avg = Vec3::from(v.wood[0].vertices[tri[0] as usize].normal)
                    + Vec3::from(v.wood[0].vertices[tri[1] as usize].normal)
                    + Vec3::from(v.wood[0].vertices[tri[2] as usize].normal);
                if fnm.dot(avg) >= 0.0 {
                    outward += 1;
                }
            }
            assert!(
                outward * 100 / total >= 98,
                "wood triangles must wind CCW outward: {outward}/{total}"
            );
            // Every foliage card vertex carries the species' botanical leaf grain & valid UVs.
            assert!(!v.foliage[0].vertices.is_empty());
            for vt in &v.foliage[0].vertices {
                assert_eq!((vt.detail >> 8) & 0xff, grain as u32);
                assert!(vt.grain[0].abs() <= 1.01 && (0.0..=1.01).contains(&vt.grain[1]));
            }
        }
    }
}
#[test]
fn felled_clusters_are_the_standing_builder_at_one_anchor() {
    // A felled branch's cluster is literally the standing crown builder run on a
    // one-anchor skeleton: same vertices, indices, grain and tokens at every LOD.
    for (profile, grain) in [
        (CrownProfile::Cone, Grain::LeafNeedleSpray),
        (CrownProfile::Ellipsoid, Grain::LeafBroad),
    ] {
        let spec = sample_spec(profile, grain);
        let clusters = super::build_clusters(&spec, 4242);
        let skel = SkeletonData {
            ref_dbh: 0.3,
            ref_height: 2.0,
            crown_base: 0.0,
            crown_center: Vec3::ZERO,
            crown_radius: 1.0,
            lobes: Vec::new(),
            branches: Vec::new(),
            anchors: vec![AnchorData {
                pos: Vec3::ZERO,
                dir: Vec3::Y,
                size: 0.55,
                seed: 0.5,
            }],
        };
        let standing = super::build_foliage_lods(&spec, &skel, 4242);
        for lod in 0..3 {
            assert_eq!(
                clusters[lod].vertices, standing[lod].vertices,
                "lod {lod}: same cards"
            );
            assert_eq!(clusters[lod].indices, standing[lod].indices);
            assert!(!clusters[lod].vertices.is_empty());
            for vt in &clusters[lod].vertices {
                assert_eq!((vt.detail >> 8) & 0xff, grain as u32, "lod {lod} grain");
                assert_eq!(
                    vt.material & 0xffff,
                    u32::from(spec.leaves_token),
                    "lod {lod} token"
                );
            }
        }
        assert!(clusters[0].indices.len() >= clusters[2].indices.len());
    }
}
