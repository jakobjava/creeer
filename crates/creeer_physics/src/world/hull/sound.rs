//! Mass properties and decode validation for a hull (split from `hull.rs` for the
//! file-length gate): the one fan both construction and validation use.

use super::{Edge, Face};
use creeer_math::glam::{DMat3, DVec3};

/// Volume (m³), centroid (m) and spread about the centroid (m²) of the solid the
/// faces enclose: fans of tetrahedra from the mean of the corners (an inner point
/// of a convex hull). The one formula both `Hull::new` (via `centre`) and decode
/// validation (`sound`) use, so a stored volume/spread can be checked against the
/// corners exactly as built values were computed.
pub(super) fn mass_props(vertices: &[DVec3], faces: &[Face]) -> (f64, DVec3, DMat3) {
    #[allow(clippy::cast_precision_loss)] // a few corners
    let inner = vertices.iter().sum::<DVec3>() / vertices.len() as f64;
    let (mut volume, mut moment, mut second) = (0.0, DVec3::ZERO, DMat3::ZERO);
    let outer = |v: DVec3| DMat3::from_cols(v * v.x, v * v.y, v * v.z);
    for face in faces {
        let p = |k: usize| vertices[face.ring[k]] - inner;
        for k in 1..face.ring.len() - 1 {
            let (a, b, c) = (p(0), p(k), p(k + 1));
            let det = a.dot(b.cross(c));
            volume += det / 6.0;
            moment += (a + b + c) * (det / 24.0);
            // ∫ x·xᵀ over the tetrahedron (0, a, b, c).
            second += (outer(a) + outer(b) + outer(c) + outer(a + b + c)) * (det / 120.0);
        }
    }
    let offset = moment / volume;
    let centroid = inner + offset;
    let spread = (second - outer(offset) * volume) * (1.0 / volume);
    (volume, centroid, spread)
}

/// Whether decoded hull data is geometrically a hull as `Hull::new` builds them:
/// unit outward normals, distinct coplanar CCW rings, a sound face rectangle, edges
/// matching the rings, and radius/spread/volume agreeing with the corners. A corrupt
/// or hand-edited save must be refused here, never stepped (a zero normal would lose
/// the contact exactly when the hulls penetrate; a negative radius would never be
/// pair-tested at all). Tolerances are loose beside the exactness of built hulls.
pub(super) fn sound(
    vertices: &[DVec3],
    faces: &[Face],
    edges: &[Edge],
    volume: f64,
    spread: DMat3,
    radius: f64,
) -> bool {
    // Sizes a save may hold (as `structure/save.rs` bounds its numbers).
    if vertices.iter().any(|v| v.abs().max_element() > 1e18) {
        return false;
    }
    let radius_calc = vertices.iter().map(|v| v.length()).fold(0.0, f64::max);
    let scale = radius_calc.max(1e-30);
    let tol = 1e-6 * scale;
    if radius < 0.0 || (radius - radius_calc).abs() > tol {
        return false;
    }
    // The hull lies in its bounding ball: no volume larger than the ball's.
    if volume > 4.19 * radius_calc * radius_calc * radius_calc * (1.0 + 1e-6) {
        return false;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = vertices.iter().sum::<DVec3>() / vertices.len() as f64;
    // Every directed ring edge appears once, with its reverse: a closed surface.
    let mut directed = std::collections::HashSet::new();
    for face in faces {
        for k in 0..face.ring.len() {
            if !directed.insert((face.ring[k], face.ring[(k + 1) % face.ring.len()])) {
                return false;
            }
        }
    }
    if directed.iter().any(|&(a, b)| !directed.contains(&(b, a))) {
        return false;
    }
    // The stored edges are the rings' edges (either order).
    let mut recomputed = crate::world::hull_build::edges(faces);
    let mut stored = edges.to_vec();
    let key = |e: &Edge| (e.ends, e.faces);
    recomputed.sort_by_key(key);
    stored.sort_by_key(key);
    if recomputed != stored {
        return false;
    }
    for face in faces {
        let n = face.normal;
        if (n.length() - 1.0).abs() > 1e-6 {
            return false;
        }
        let ring: Vec<DVec3> = face.ring.iter().map(|&i| vertices[i]).collect();
        let len = ring.len();
        let mut distinct: Vec<usize> = face.ring.clone();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct.len() != len {
            return false;
        }
        let mut newell = DVec3::ZERO;
        for k in 0..len {
            let (a, b, c) = (ring[k], ring[(k + 1) % len], ring[(k + 2) % len]);
            if a == b || (n.dot(a) - face.offset).abs() > tol || n.dot(a - mean) <= 0.0 {
                return false;
            }
            // Convex and counter-clockwise seen from outside.
            if (b - a).cross(c - b).dot(n) <= 0.0 {
                return false;
            }
            newell += a.cross(b);
        }
        if newell.dot(n) <= 0.0 {
            return false;
        }
        // The face rectangle: a non-degenerate rectangle in the face plane, its
        // fourth corner closing the parallelogram of the other three.
        let [c0, c1, c2, c3] = face.rectangle;
        let (u, v) = (c1 - c0, c3 - c0);
        if u.length() <= 1e-9 * scale
            || v.length() <= 1e-9 * scale
            || u.dot(v).abs() > 1e-6 * u.length() * v.length()
            || (c2 - (c1 + c3 - c0)).length() > tol
            || face
                .rectangle
                .iter()
                .any(|&c| (n.dot(c) - face.offset).abs() > tol)
        {
            return false;
        }
    }
    // Volume and spread agree with the corners: recomputed with the very fan
    // `Hull::new` builds them by (`mass_props`), in this frame (both are
    // translation-invariant about the recomputed centroid). Tolerances are
    // relative 1e-6, loose beside built-hull exactness (the recompute differs
    // from the stored values only by the centroid shift's rounding), a floor of
    // 1e-9·scale² for spread entries that are legitimately near zero.
    let (volume_calc, _, spread_calc) = mass_props(vertices, faces);
    if !volume_calc.is_finite()
        || volume_calc <= 0.0
        || (volume - volume_calc).abs() > 1e-6 * volume_calc
    {
        return false;
    }
    let spread_mag = spread_calc
        .to_cols_array()
        .iter()
        .fold(0.0_f64, |m, &x| m.max(x.abs()));
    let spread_tol = 1e-6 * spread_mag + 1e-9 * scale * scale;
    if (spread - spread_calc)
        .to_cols_array()
        .iter()
        .any(|d| !d.is_finite() || d.abs() > spread_tol)
    {
        return false;
    }
    // The spread (∫x·xᵀdV/V about the centroid) is symmetric positive-definite:
    // symmetric, with Sylvester's minors positive (within rounding).
    let s = spread;
    let smax = s
        .to_cols_array()
        .iter()
        .fold(0.0_f64, |m, &x| m.max(x.abs()));
    let sym = (s.x_axis.y - s.y_axis.x).abs() <= 1e-9 * (1.0 + smax)
        && (s.x_axis.z - s.z_axis.x).abs() <= 1e-9 * (1.0 + smax)
        && (s.y_axis.z - s.z_axis.y).abs() <= 1e-9 * (1.0 + smax);
    let minor2 = s.x_axis.x * s.y_axis.y - s.x_axis.y * s.y_axis.x;
    sym && s.x_axis.x + s.y_axis.y + s.z_axis.z > 0.0
        && s.x_axis.x >= -1e-9 * (1.0 + smax)
        && minor2 >= -1e-9 * (1.0 + smax) * (1.0 + smax)
        && s.determinant() > 0.0
}
