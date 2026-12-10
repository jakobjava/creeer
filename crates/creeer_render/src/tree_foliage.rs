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
        branches: Vec::new(),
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
#[path = "tree_foliage_tests.rs"]
mod tests;
