//! Convex-ridge contact normal for pushed wedge strokes (`drag.rs`).
//!
//! When a rigid wedge rests on a flat face away from edges it presses along
//! `-hit.normal`. When it presses close to a sharp convex ridge between two
//! exterior faces (within a fraction of its edge width), both faces support
//! the contact so the blade drives along the normalized sum of their inward
//! normals. Pure solid geometry — no material or tool identity (LAWS 1, 5, 7).

use creeer_math::glam::DVec3;
use creeer_sim::solid::{SolidBody, SolidHit};

/// Angle cosine band between faces forming a distinct convex ridge (~41°–104°),
/// excluding near-coplanar facets and opposite sides of a thin slab.
const MAX_RIDGE_COS: f64 = 0.75;
const MIN_RIDGE_COS: f64 = -0.25;

/// Distance (m) past an adjacent face tested to ensure it faces open air
/// rather than an internal seam between neighbouring cells.
const EXTERIOR_PROBE_M: f64 = 0.001;

/// Inward drive normal (body-local unit vector) for a wedge touching `solid`
/// at `hit` with contact reach `reach_m`. On flat faces (no exterior convex
/// neighbour within `reach_m`) this returns `-hit.normal` exactly.
pub(super) fn wedge_inward_normal(solid: &SolidBody, hit: &SolidHit, reach_m: f64) -> DVec3 {
    let n0 = hit.normal.normalize_or_zero();
    if n0 == DVec3::ZERO || !(reach_m.is_finite() && reach_m > 0.0) {
        return DVec3::ZERO;
    }
    let cells = solid.cells();
    let Some(cell) = cells.get(hit.cell) else {
        return -n0;
    };
    let mut sum = -n0;
    for f in &cell.faces {
        let dot = f.normal.dot(n0);
        if dot <= MIN_RIDGE_COS || dot >= MAX_RIDGE_COS {
            continue;
        }
        let plane_dist = f.offset - f.normal.dot(hit.point);
        if plane_dist < -1e-4 || plane_dist > reach_m {
            continue;
        }
        let probe = hit.point + f.normal * (plane_dist.max(0.0) + EXTERIOR_PROBE_M);
        let internal = cells.iter().enumerate().any(|(ci, other)| {
            ci != hit.cell
                && other
                    .faces
                    .iter()
                    .all(|of| of.normal.dot(probe) <= of.offset + 1e-6)
        });
        if !internal {
            sum -= f.normal;
        }
    }
    sum.normalize_or(-n0)
}
