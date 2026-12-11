//! Half-space plane builders for the cut primitives in `ops.rs` (split for the line limit).

use super::PlaneExtent;
use super::subtract::Plane;
use creeer_math::det;
use creeer_math::glam::DVec3;

type Aabb = (DVec3, DVec3);

/// Builds the 5 half-space planes and conservative AABB for a V-wedge.
pub(super) fn wedge_planes(
    point: DVec3,
    into: DVec3,
    edge: DVec3,
    depth: f64,
    half_angle: f64,
    half_width: f64,
) -> Option<(Vec<Plane>, DVec3, DVec3)> {
    let into = into.normalize_or_zero();
    let edge = (edge - into * edge.dot(into)).normalize_or_zero();
    if into == DVec3::ZERO
        || edge == DVec3::ZERO
        || !(depth > 1e-4 && half_angle > 0.02 && half_angle < 1.45 && half_width > 1e-4)
    {
        return None;
    }
    let side = into.cross(edge).normalize();
    let apex = point + into * depth;
    let (sa, ca) = (det::sin(half_angle), det::cos(half_angle));
    let n_up = (side * ca + into * sa).normalize();
    let n_dn = (-side * ca + into * sa).normalize();
    let back_reach = (depth * 1.5).max(0.15);
    let back_pt = point - into * back_reach;
    let planes = vec![
        (n_up, n_up.dot(apex)),
        (n_dn, n_dn.dot(apex)),
        (edge, edge.dot(point) + half_width),
        (-edge, (-edge).dot(point) + half_width),
        (-into, (-into).dot(back_pt)),
    ];
    let mouth_half = (depth + back_reach) * det::tan(half_angle);
    let reach = depth + back_reach + half_width + mouth_half;
    let pad = DVec3::splat(reach);
    Some((planes, point - pad, point + pad))
}

/// The 2 (or 6, if bounded) planes of a planar kerf. A bounded patch is the
/// caller's oriented rectangle (M1): axes rebuilt from the normal, so the
/// footprint reaches exactly the planned extents along the blade axes.
pub(super) fn plane_slab(
    point: DVec3,
    normal: DVec3,
    kerf: f64,
    extent: Option<PlaneExtent>,
) -> Option<(Vec<Plane>, Option<Aabb>)> {
    let n = normal.normalize_or_zero();
    if n == DVec3::ZERO || !kerf.is_finite() {
        return None;
    }
    // Kerf floor 2 um: above the bond seam tolerance (1 um), below any blade (M3).
    let h = (kerf * 0.5).max(1e-6);
    let d0 = n.dot(point);
    let mut planes = vec![(n, d0 + h), (-n, -d0 + h)];
    let aabb = if let Some(e) = extent {
        if !(e.half_along.is_finite() && e.half_across.is_finite())
            || e.half_along <= 1e-4
            || e.half_across <= 1e-4
        {
            return None;
        }
        let along = (e.along - n * e.along.dot(n)).normalize_or_zero();
        if along == DVec3::ZERO {
            return None;
        }
        let across = n.cross(along);
        for (dir, half) in [
            (along, e.half_along),
            (-along, e.half_along),
            (across, e.half_across),
            (-across, e.half_across),
        ] {
            planes.push((dir, dir.dot(e.center) + half));
        }
        // Exact AABB of the rotated rectangle (plus slab half-thickness).
        let ext = along.abs() * e.half_along + across.abs() * e.half_across;
        let pad = ext + DVec3::splat(h + 0.05);
        Some((e.center - pad, e.center + pad))
    } else {
        None
    };
    Some((planes, aabb))
}

/// Builds `(sides + 2)` half-space planes and AABB for an N-sided bore prism.
/// **Inscribed** in the bit circle (flats at the apothem, corners on the
/// radius), so no corner cuts past what the energy budget paid for (M1).
pub(super) fn bore_planes(
    point: DVec3,
    axis: DVec3,
    radius: f64,
    depth: f64,
    sides: u8,
) -> Option<(Vec<Plane>, DVec3, DVec3)> {
    let ax = axis.normalize_or_zero();
    if ax == DVec3::ZERO || !(radius > 1e-4 && depth > 1e-4) {
        return None;
    }
    let n = usize::from(sides.clamp(3, 32));
    #[allow(clippy::cast_precision_loss)]
    let apothem = radius * det::cos(std::f64::consts::PI / n as f64);
    let u = ax.any_orthonormal_vector();
    let v = ax.cross(u);
    let mut planes = Vec::with_capacity(n + 2);
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let theta = std::f64::consts::TAU * (k as f64) / (n as f64);
        let dir = u * det::cos(theta) + v * det::sin(theta);
        planes.push((dir, dir.dot(point) + apothem));
    }
    planes.push((ax, ax.dot(point + ax * depth)));
    planes.push((-ax, (-ax).dot(point - ax * 0.05)));
    let end = point + ax * depth;
    let pad = DVec3::splat(radius + 0.06);
    Some((planes, point.min(end) - pad, point.max(end) + pad))
}
