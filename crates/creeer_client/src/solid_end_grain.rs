//! End grain's frame for a stem solid (`solid_meshes.rs`): the solid's stored pith axis
//! (`SolidBody::pith`, body-local centreline points index-aligned with its base rings) in
//! canonical (grain-up) coordinates, with the base radii at the same points. A cut-face
//! vertex's pith and heartwood radius are read off this polyline at its height along the
//! grain — the same axis on both sides of a cut, in every fragment, because the axis is
//! carried by the solid itself (translated with its cells, never re-derived from seeds or
//! fragment centroids).

use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::solid::{SolidBase, SolidBody};

/// A stem solid's pith polyline in canonical coordinates, with its ring radii.
pub(crate) struct EndGrainFrame {
    /// Canonical pith points (rising in `y`, the grain direction).
    pts: Vec<DVec3>,
    /// Base ring radii at the same points (m).
    radii: Vec<f64>,
}

impl EndGrainFrame {
    /// The frame for `solid` under canonical turn `turn`, if it is a stem carrying a pith
    /// axis aligned with its base rings.
    pub(crate) fn new(solid: &SolidBody, turn: DQuat) -> Option<Self> {
        let SolidBase::CurvedStem { rings, .. } = &solid.base else {
            return None;
        };
        if solid.pith.is_empty() || solid.pith.len() != rings.len() {
            return None;
        }
        Some(Self {
            pts: solid.pith.iter().map(|&p| turn * p).collect(),
            radii: rings.iter().map(|r| r.radius).collect(),
        })
    }

    /// `(pith centre, outer radius)` (m, canonical) at height `along` along the grain:
    /// linear interpolation on the polyline, clamped at its ends.
    pub(crate) fn at(&self, along: f64) -> (DVec3, f64) {
        let first = (self.pts[0], self.radii[0]);
        let last = (
            *self.pts.last().expect("non-empty"),
            *self.radii.last().expect("non-empty"),
        );
        if along <= first.0.y {
            return first;
        }
        if along >= last.0.y {
            return last;
        }
        for (i, w) in self.pts.windows(2).enumerate() {
            if along >= w[0].y && along <= w[1].y {
                let t = (along - w[0].y) / (w[1].y - w[0].y).max(1e-12);
                return (
                    w[0].lerp(w[1], t),
                    self.radii[i] + (self.radii[i + 1] - self.radii[i]) * t,
                );
            }
        }
        last
    }
}

#[cfg(test)]
#[path = "solid_end_grain_tests.rs"]
mod tests;
