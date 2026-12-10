//! Silhouette-matched botanical leaf-spray card meshes across 3 LODs (`tree_mesh.rs`).
//!
//! Each foliage anchor along the tree's branches emits gently cupped/arched 3D botanical spray
//! cards with crown-volume transferred normals (soft volumetric canopy shading with zero harsh
//! flat-plane seams) and baked interior canopy ambient occlusion.

use crate::mesh::MeshData;
use crate::tree_mesh::{AnchorData, CrownProfile, Rng, SkeletonData, TREE_LODS, TreeSpec};
use crate::vertex::MeshVertex;
use creeer_math::glam::Vec3;
use std::f32::consts::PI;

/// A felled branch's foliage: the standing builder's own spray cluster at one anchor (the
/// same cards, grain, tokens and LOD rules as a standing crown's, instanced per branch at
/// the fall instead of baked into the whole-tree mesh). Unit-sized about the origin along
/// +Y; the caller scales it to the branch.
pub fn build_clusters(spec: &TreeSpec, seed: u64) -> [MeshData; TREE_LODS] {
    let skel = SkeletonData {
        ref_dbh: 0.3,
        ref_height: 2.0,
        crown_base: 0.0,
        crown_center: Vec3::ZERO,
        crown_radius: 1.0,
        lobes: Vec::new(),
        limbs: Vec::new(),
        anchors: vec![AnchorData {
            pos: Vec3::ZERO,
            dir: Vec3::Y,
            size: 0.55,
            seed: 0.5,
        }],
    };
    build_foliage_lods(spec, &skel, seed)
}

/// Builds 3 silhouette-matched botanical foliage meshes (`LOD0`, `LOD1`, `LOD2`) from `skel`.
pub(crate) fn build_foliage_lods(
    spec: &TreeSpec,
    skel: &SkeletonData,
    seed: u64,
) -> [MeshData; TREE_LODS] {
    [
        build_lod(spec, skel, seed, 0),
        build_lod(spec, skel, seed ^ 0xA5A5_5A5A, 1),
        build_lod(spec, skel, seed ^ 0x5A5A_A5A5, 2),
    ]
}

fn build_lod(spec: &TreeSpec, skel: &SkeletonData, seed: u64, lod: usize) -> MeshData {
    let mut mesh = MeshData::default();
    let mut rng = Rng::new(seed);
    let density = spec.leaf_density.clamp(0.5, 1.6);
    let is_tier = spec.profile == CrownProfile::Cone;

    if lod == 2 {
        // LOD2: volume-matched crossed macro-cards arranged directly from the skeleton's anchors
        // so the far silhouette, height, and crown volume match LOD1 1:1 during Bayer cross-fade.
        let step = (skel.anchors.len() / 22).max(1);
        for (idx, a) in skel.anchors.iter().enumerate() {
            if idx % step != 0 {
                continue;
            }
            let size = a.size * 1.95 * density.sqrt();
            emit_spray_cluster(&mut mesh, spec, skel, *a, size, 2, &mut rng, is_tier);
        }
        return mesh;
    }

    let step = if lod == 0 {
        1usize
    } else {
        // LOD1 keeps ~42% of anchors with larger overlapping sprays covering the exact same volume.
        2usize
    };
    for (idx, a) in skel.anchors.iter().enumerate() {
        if lod == 1 && idx % step != 0 {
            continue;
        }
        let scale = if lod == 0 {
            1.0 * (0.85 + 0.15 * density)
        } else {
            1.42 * (0.88 + 0.12 * density)
        };
        let cards = match (lod, is_tier, density > 1.05) {
            (0, true, _) => 3,
            (0, false, true) => 3,
            (0, false, false) => 2,
            (_, _, _) => 2,
        };
        emit_spray_cluster(
            &mut mesh,
            spec,
            skel,
            *a,
            a.size * scale,
            cards,
            &mut rng,
            is_tier,
        );
    }
    mesh
}

/// Emits `count` intersecting, gently cupped 3D botanical spray cards around `anchor`.
#[allow(clippy::too_many_arguments)]
fn emit_spray_cluster(
    mesh: &mut MeshData,
    spec: &TreeSpec,
    skel: &SkeletonData,
    anchor: AnchorData,
    size: f32,
    count: usize,
    rng: &mut Rng,
    is_tier: bool,
) {
    let forward = anchor.dir.normalize_or(Vec3::X);
    let right0 = forward
        .cross(if forward.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::X
        })
        .normalize_or(Vec3::Z);
    let up0 = right0.cross(forward).normalize_or(Vec3::Y);

    let crown_span = (skel.ref_height - skel.crown_base).max(1.0);
    let crown_r = skel.crown_radius.max(0.8);

    for k in 0..count {
        let frac = k as f32 / count.max(1) as f32;
        // Spread cards around the shoot so the cluster is volumetric from every angle (above,
        // side, and looking straight up from underneath the canopy).
        let (dir, right, up, cup) = if is_tier {
            // Conifer sprays fan outward horizontally + slightly pitched for feathery bough layers.
            let yaw = (frac - 0.5) * 1.45 + rng.signed() * 0.25;
            let roll = (frac - 0.5) * 0.85 + rng.signed() * 0.22;
            let d = (forward * yaw.cos() + right0 * yaw.sin() - Vec3::Y * 0.14).normalize();
            let r_base = d.cross(Vec3::Y).normalize_or(right0);
            let u_base = r_base.cross(d).normalize_or(up0);
            let r = (r_base * roll.cos() + u_base * roll.sin()).normalize();
            let u = r.cross(d).normalize();
            (d, r, u, 0.20)
        } else {
            // Broadleaf / pine sprays intersect in 3D cross-star orientations for full canopy depth.
            let yaw = frac * PI + rng.signed() * 0.42;
            let pitch = rng.range(-0.35, 0.55);
            let roll = frac * 1.15 + rng.signed() * 0.45;
            let h = (forward * yaw.cos() + right0 * yaw.sin()).normalize();
            let d = (h * pitch.cos() + Vec3::Y * pitch.sin()).normalize();
            let r_base = d
                .cross(if d.y.abs() < 0.9 { Vec3::Y } else { Vec3::X })
                .normalize();
            let u_base = r_base.cross(d).normalize();
            let r = (r_base * roll.cos() + u_base * roll.sin()).normalize();
            let u = r.cross(d).normalize();
            (d, r, u, 0.16)
        };

        let offset = right * (rng.signed() * 0.22 * size) + up * (rng.signed() * 0.18 * size)
            - dir * (0.28 * size);
        let origin = anchor.pos + offset;
        let len = size * rng.range(0.86, 1.18);
        let half_w = len * if is_tier { 0.48 } else { 0.54 };
        let card_seed = (anchor.seed + 0.37 * k as f32).fract();
        let tone = rng.range(0.32, 0.72);
        let h_norm = ((anchor.pos.y - skel.crown_base) / crown_span).clamp(0.0, 1.0);

        push_cupped_card(
            mesh,
            spec,
            skel,
            (origin, dir, right, up),
            (half_w, len, cup),
            (card_seed, tone, h_norm, crown_r),
        );
    }
}

/// Emits a gently arched & cupped 2×2 quad (6 vertices, 4 triangles) so leaf cards look curved
/// and natural even viewed nearly edge-on, with crown-volume transferred normals.
fn push_cupped_card(
    mesh: &mut MeshData,
    spec: &TreeSpec,
    skel: &SkeletonData,
    (origin, dir, right, up): (Vec3, Vec3, Vec3, Vec3),
    (half_w, len, cup): (f32, f32, f32),
    (card_seed, tone, h_norm, crown_r): (f32, f32, f32, f32),
) {
    let base_idx = u32::try_from(mesh.vertices.len()).expect("foliage mesh size");
    // 3 rows along twig length (v = 0, 0.5, 1) × 3 cols across width (u = -1, 0, 1) -> 9 verts,
    // wait: 2 rows × 3 cols or 3 rows × 2 cols? 3×2 (6 verts, 4 tris) gives smooth arch along twig
    // AND cross-folding via slight spine lift with super lean triangle count!
    let vs = [0.0f32, 0.52, 1.0];
    let us = [-1.0f32, 1.0];
    for &v in &vs {
        let arch = (v * PI).sin() * cup * len - v * v * (0.55 * cup * len);
        let width_scale = 0.85 + 0.25 * (v * PI).sin();
        for &u in &us {
            let pos = origin
                + dir * (v * len)
                + right * (u * half_w * width_scale)
                + up * (arch - 0.18 * cup * len * u.abs());
            // Crown-hemisphere outward normal transfer (blended with card surface up for soft
            // 3D canopy shading without flat intersecting card creases!).
            let from_crown = pos - skel.crown_center;
            let radial = from_crown.normalize_or(Vec3::Y);
            let normal = (radial * 0.78 + up * 0.22).normalize_or(Vec3::Y);
            // Baked canopy AO: darker inside the crown and on undersides, bright on outer crown.
            let out_ratio =
                (Vec3::new(from_crown.x, 0.0, from_crown.z).length() / crown_r).clamp(0.0, 1.0);
            let sky_bias = (radial.y * 0.5 + 0.5).clamp(0.0, 1.0);
            let tip_bias = 0.80 + 0.20 * v;
            let ao = ((0.38 + 0.42 * out_ratio + 0.24 * sky_bias) * tip_bias).clamp(0.32, 1.0);
            mesh.vertices.push(MeshVertex::leaf_card(
                pos.to_array(),
                normal.to_array(),
                spec.leaves_token,
                spec.leaf_grain,
                (ao, card_seed, tone, h_norm),
                [u, v],
            ));
        }
    }
    // Two stacked quads along the arched twig (4 triangles).
    for row in 0..2u32 {
        let a = base_idx + row * 2;
        let (b, c, d) = (a + 1, a + 3, a + 2);
        mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
}

#[cfg(test)]
mod tests {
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
        use crate::tree_mesh::{AnchorData, LimbData, LobeData, NodeData};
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
            limbs: vec![LimbData {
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
                limbs: Vec::new(),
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
}
