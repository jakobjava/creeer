//! The rings of vertices round the faces a split leaves (`clip.rs`).

use creeer_math::det;
use creeer_math::glam::DVec3;

pub(super) fn push_unique(ring: &mut Vec<usize>, idx: usize) {
    if ring.last() != Some(&idx) {
        ring.push(idx);
    }
}

pub(super) fn polygon_area(verts: &[DVec3], ring: &[usize], normal: DVec3) -> f64 {
    let p0 = verts[ring[0]];
    let mut sum = DVec3::ZERO;
    for k in 1..ring.len() - 1 {
        sum += (verts[ring[k]] - p0).cross(verts[ring[k + 1]] - p0);
    }
    0.5 * sum.dot(normal)
}

/// Orders `indices` counter-clockwise when viewed from `+normal`.
pub(super) fn sort_cap_ring(verts: &[DVec3], indices: &[usize], normal: DVec3) -> Vec<usize> {
    #[allow(clippy::cast_precision_loss)]
    let center = indices.iter().map(|&i| verts[i]).sum::<DVec3>() / indices.len() as f64;
    let u = normal.any_orthonormal_vector();
    let v = normal.cross(u);
    let mut keyed: Vec<(f64, usize)> = indices
        .iter()
        .map(|&i| {
            let rel = verts[i] - center;
            (det::atan2(rel.dot(v), rel.dot(u)), i)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut ring: Vec<usize> = Vec::with_capacity(keyed.len());
    for (_, idx) in keyed {
        if let Some(&prev) = ring.last()
            && verts[prev].distance_squared(verts[idx]) < 1e-14
        {
            continue;
        }
        ring.push(idx);
    }
    if ring.len() > 1 && verts[ring[0]].distance_squared(verts[*ring.last().unwrap()]) < 1e-14 {
        ring.pop();
    }
    ring
}
