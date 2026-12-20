//! End grain's frame for a stem solid (`solid_meshes.rs`): the solid's stored pith axis
//! (`SolidBody::pith`, body-local centreline points index-aligned with its base rings) in
//! canonical (grain-up) coordinates, with the base radii at the same points. A cut-face
//! vertex's pith and heartwood radius are read off this polyline at its height along the
//! grain — the same axis on both sides of a cut, in every fragment, because the axis is
//! carried by the solid itself (translated with its cells, never re-derived from seeds or
//! fragment centroids).

use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::solid::{Shape, SolidBase, SolidBody};

/// A stem solid's pith polyline in canonical coordinates, with its ring radii.
pub(crate) struct EndGrainFrame {
    /// Canonical pith points (rising in `y`, the grain direction).
    pts: Vec<DVec3>,
    /// Base ring radii at the same points (m).
    radii: Vec<f64>,
}

impl EndGrainFrame {
    /// The frame for `solid` under canonical turn `turn`, if it carries a pith axis.
    /// Radii come from the recipe rings when the solid is still its recipe; for an edited
    /// (cells) stem they are derived from the cell vertices near each pith point (the
    /// frustum rings' vertices, within a few millimetres of the true surface radius).
    pub(crate) fn new(solid: &SolidBody, turn: DQuat) -> Option<Self> {
        if solid.pith.is_empty() {
            return None;
        }
        let radii: Vec<f64> = match &solid.shape {
            Shape::Recipe(SolidBase::CurvedStem { rings, .. })
                if rings.len() == solid.pith.len() =>
            {
                rings.iter().map(|r| r.radius).collect()
            }
            _ => {
                let grain = solid.grain?;
                let cells = solid.cells();
                solid
                    .pith
                    .iter()
                    .map(|&p| {
                        let along = p.dot(grain);
                        let mut best = 0.0f64;
                        for cell in cells.iter() {
                            for &v in &cell.vertices {
                                if (v.dot(grain) - along).abs() > 0.3 {
                                    continue;
                                }
                                let off = v - p;
                                let perp = off - grain * off.dot(grain);
                                best = best.max(perp.length());
                            }
                        }
                        if best > 0.0 { best } else { 0.008 }
                    })
                    .collect()
            }
        };
        if radii.len() != solid.pith.len() {
            return None;
        }
        Some(Self {
            pts: solid
                .pith
                .iter()
                .map(|&p| turn * (p - solid.grain_origin))
                .collect(),
            radii,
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
