//! Silhouette-matched botanical leaf-spray card meshes across 3 LODs (`tree_mesh.rs`).
//!
//! Each foliage anchor along the tree's branches emits gently cupped/arched 3D botanical spray
//! cards with crown-volume transferred normals (soft volumetric canopy shading with zero harsh
//! flat-plane seams) and baked interior canopy ambient occlusion.

use crate::mesh::MeshData;
use crate::tree_mesh::{CrownProfile, FoliageAnchor, Rng, TREE_LODS, TreeSkeleton, TreeSpec};
use crate::vertex::MeshVertex;
use creeer_math::glam::Vec3;
use std::f32::consts::PI;

/// Builds 3 silhouette-matched botanical foliage meshes (`LOD0`, `LOD1`, `LOD2`) from `skel`.
pub(crate) fn build_foliage_lods(
    spec: &TreeSpec,
    skel: &TreeSkeleton,
    seed: u64,
) -> [MeshData; TREE_LODS] {
    [
        build_lod(spec, skel, seed, 0),
        build_lod(spec, skel, seed ^ 0xA5A5_5A5A, 1),
        build_lod(spec, skel, seed ^ 0x5A5A_A5A5, 2),
    ]
}

fn build_lod(spec: &TreeSpec, skel: &TreeSkeleton, seed: u64, lod: usize) -> MeshData {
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
    skel: &TreeSkeleton,
    anchor: FoliageAnchor,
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
    skel: &TreeSkeleton,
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
    use crate::tree_mesh::{CrownProfile, TreeSpec, build_variants};
    use crate::vertex::Grain;

    fn sample_spec(profile: CrownProfile, leaf_grain: Grain) -> TreeSpec {
        TreeSpec {
            dbh_range: (0.20, 0.72),
            height_abc: (1.75, 0.16, 2.0),
            taper: 0.72,
            crown_ratio: 0.65,
            profile,
            crown_radius: (1.1, 7.5),
            branch_spacing: 0.60,
            branches_per_node: (2, 4),
            branch_angle_rad: (45f32.to_radians(), 80f32.to_radians()),
            root_flare: 1.65,
            flare_height: 1.5,
            buttress_roots: 5,
            flute_depth: 0.36,
            trunk_curve: 0.02,
            gnarl: 0.45,
            crown_split: if profile == CrownProfile::Cone {
                1.0
            } else {
                0.62
            },
            fork_spread: 0.55,
            branch_droop: 0.18,
            tip_lift: 0.24,
            leaf_grain,
            leaf_card_size: 0.95,
            leaf_density: 1.0,
            bark_token: 3,
            marks_token: None,
            leaves_token: 7,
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
            let variants = build_variants(&sample_spec(profile, grain), 12345);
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
}
