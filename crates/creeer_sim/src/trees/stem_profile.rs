//! A grown tree's stem profile on the one skeleton (`skeleton.rs`): its centreline and
//! surface radius by height, and the rings a promoted stem solid is built from.

use super::grow::Tree;
use super::skeleton::StemRingData;
use crate::solid::StemRing;
use creeer_math::glam::DVec3;

impl Tree {
    /// The centreline point at height `z` (m, tree frame): interpolated on the stem rings,
    /// and above the trunk branch (a crown split) on the spine samples.
    pub fn centreline_at(&self, z: f64) -> DVec3 {
        let last_ring_z = self
            .stem_rings
            .last()
            .map_or(f64::NEG_INFINITY, |r| r.centre.z);
        if z <= last_ring_z || self.spine_points.is_empty() {
            if self.stem_rings.is_empty() {
                return DVec3::new(0.0, 0.0, z);
            }
            interp_rings(&self.stem_rings, z).0
        } else {
            interp_points(&self.spine_points, z)
        }
    }

    /// The stem's surface radius at height `z` (m): the mean fluted radius of `stem_rings`
    /// (the round surface a solid carries), tapering analytically above the trunk branch.
    pub fn surface_radius(&self, z: f64) -> f64 {
        let last_ring_z = self
            .stem_rings
            .last()
            .map_or(f64::NEG_INFINITY, |r| r.centre.z);
        if z <= last_ring_z && !self.stem_rings.is_empty() {
            interp_rings(&self.stem_rings, z).1
        } else {
            self.radius(z)
        }
    }

    /// The [`StemRing`]s of this stem between heights `from` and `to` (tree frame), shifted by
    /// `-origin`: the promoted stem solid's rings, on the drawn centreline at the drawn radii.
    /// Rings at the ends and at every centreline ring between them, strictly rising in `z`.
    pub fn stem_solid_rings(&self, from: f64, to: f64, origin: DVec3) -> Vec<StemRing> {
        let zs = self.stem_zs(from, to);
        let mut rings = Vec::with_capacity(zs.len());
        for z in zs {
            if rings
                .last()
                .is_some_and(|r: &StemRing| (r.center.z - (z - origin.z)).abs() < 1e-9)
            {
                continue;
            }
            rings.push(StemRing {
                center: self.centreline_at(z) - origin,
                radius: self.surface_radius(z).max(0.008),
            });
        }
        rings
    }

    /// The heights `stem_solid_rings` samples between `from` and `to`: the ends and every
    /// centreline ring height inside them.
    fn stem_zs(&self, from: f64, to: f64) -> Vec<f64> {
        let mut zs: Vec<f64> = vec![from];
        for r in &self.stem_rings {
            if r.centre.z > from && r.centre.z < to {
                zs.push(r.centre.z);
            }
        }
        zs.push(to);
        zs
    }

    /// The pith axis points for a stem solid built from `from`..`to` (tree frame), shifted by
    /// `-origin` and index-aligned with `stem_solid_rings(from, to, origin)`: the centreline
    /// plus the lean's eccentricity — compression wood grows wider on the leaning side, so
    /// the pith drifts down-lean as the stem rises (`tilt` × height × 0.3, capped at a third
    /// of the radius). Stored on the solid at build and carried by every fragment, so both
    /// sides of a cut centre their rings on this same axis.
    pub fn stem_pith_points(&self, from: f64, to: f64, origin: DVec3) -> Vec<DVec3> {
        self.pith_points_at(&self.stem_zs(from, to), origin)
    }

    /// The pith axis points at given heights `zs` (the same eccentricity law as
    /// [`stem_pith_points`](Self::stem_pith_points)), shifted by `-origin`: for a stem
    /// solid whose rings sample heights of the caller's choosing.
    pub(crate) fn pith_points_at(&self, zs: &[f64], origin: DVec3) -> Vec<DVec3> {
        let lean = DVec3::new(self.tilt.x, self.tilt.y, 0.0);
        zs.iter()
            .map(|&z| {
                let mut ecc = lean * (z * 0.3);
                let cap = 0.35 * self.surface_radius(z);
                let len = ecc.length();
                if len > cap && len > 0.0 {
                    ecc *= cap / len;
                }
                self.centreline_at(z) + ecc - origin
            })
            .collect()
    }
}

/// Interpolated `(centre, radius)` of `rings` at height `z`, clamped to the end rings.
fn interp_rings(rings: &[StemRingData], z: f64) -> (DVec3, f64) {
    let first = &rings[0];
    let last = &rings[rings.len() - 1];
    if z <= first.centre.z {
        return (first.centre, first.radius);
    }
    if z >= last.centre.z {
        return (last.centre, last.radius);
    }
    for w in rings.windows(2) {
        let (a, b) = (w[0], w[1]);
        if z >= a.centre.z && z <= b.centre.z {
            let span = (b.centre.z - a.centre.z).max(1e-12);
            let t = (z - a.centre.z) / span;
            return (
                a.centre.lerp(b.centre, t),
                a.radius + (b.radius - a.radius) * t,
            );
        }
    }
    (last.centre, last.radius)
}

/// Interpolated point of centreline `points` (rising in `z`) at height `z`, clamped at the ends.
fn interp_points(points: &[DVec3], z: f64) -> DVec3 {
    let first = points[0];
    let last = points[points.len() - 1];
    if z <= first.z {
        return first;
    }
    if z >= last.z {
        return last;
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if z >= a.z && z <= b.z {
            let span = (b.z - a.z).max(1e-12);
            return a.lerp(b, (z - a.z) / span);
        }
    }
    last
}
