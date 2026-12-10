//! A standing tree's aim geometry (`tree_view.rs`): tapered centreline segments and the
//! segment ray test, so the crosshair lands on the drawn trunk (the skeleton's rings).

use creeer_math::glam::DVec3;
use creeer_sim::trees::Tree;

/// A tree's aim segments: consecutive centreline rings (centre, end radii), extended above
/// the trunk branch on its spine samples (analytic taper there, past a crown split).
pub(crate) fn stem_segments(tree: &Tree) -> Vec<(DVec3, DVec3, f64, f64)> {
    let mut pts: Vec<(DVec3, f64)> = tree
        .stem_rings
        .iter()
        .map(|r| (r.centre, r.radius))
        .collect();
    let last_z = pts.last().map_or(f64::NEG_INFINITY, |(c, _)| c.z);
    for &p in &tree.spine_points {
        if p.z > last_z && p.z <= tree.height {
            pts.push((p, tree.radius(p.z).max(0.008)));
        }
    }
    if pts.len() < 2 {
        pts.push((DVec3::new(0.0, 0.0, tree.height), 0.008));
    }
    pts.windows(2)
        .map(|w| (w[0].0, w[1].0, w[0].1, w[1].1))
        .collect()
}

/// Ray `o + t·d` (unit `d`, tree frame) against one tapered centreline segment `a → b`:
/// the infinite-cylinder quadratic at the mean radius, refined once at the hit's radius.
/// Returns `(t, height)` with the height at the clamped axial point.
pub(crate) fn segment_hit(
    o: DVec3,
    d: DVec3,
    a: DVec3,
    b: DVec3,
    ra: f64,
    rb: f64,
) -> Option<(f64, f64)> {
    let axis = b - a;
    let len = axis.length();
    if len < 1e-9 {
        return None;
    }
    let u = axis / len;
    let w0 = o - a;
    let dv = d - u * d.dot(u);
    let wv = w0 - u * w0.dot(u);
    let solve = |r: f64| -> Option<f64> {
        let (qa, qb, qc) = (dv.dot(dv), 2.0 * dv.dot(wv), wv.dot(wv) - r * r);
        if qa < 1e-12 {
            return None;
        }
        let disc = qb * qb - 4.0 * qa * qc;
        if disc < 0.0 {
            return None;
        }
        let t = (-qb - disc.sqrt()) / (2.0 * qa);
        (t >= 0.0).then_some(t)
    };
    let t0 = solve(0.5 * (ra + rb))?;
    let s0 = ((o + d * t0 - a).dot(u)).clamp(0.0, len);
    let t = solve(ra + (rb - ra) * (s0 / len)).unwrap_or(t0);
    let s = ((o + d * t - a).dot(u)).clamp(0.0, len);
    // The hit must land on the segment (a hair of slack for the radius refinement).
    if ((o + d * t - a).dot(u) - s).abs() > 0.05 * len + 0.02 {
        return None;
    }
    Some((t, (a + u * s).z))
}
