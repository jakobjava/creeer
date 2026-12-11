//! Cross-sheet reference ticks for a folio (split from draft for the file-length limit).

use crate::draft::{CrossRef, Folio};
use creeer_math::glam::DVec3;

impl Folio {
    /// Finds where members on *other* sheets intersect `sheet_idx`'s plane (within a sheet
    /// thickness margin), returned as 2D [`CrossRef`]s on `sheet_idx`. The tick sits at the
    /// crossing — or, for a member ending just short of the plane, at its nearest tip (the
    /// crossing parameter clamped to the segment, never the projected midpoint: decimetres
    /// off for a diagonal) — and its box is the member's cross-section footprint on the
    /// target plane: its width axis (in its own sheet, across its length) and its thickness
    /// axis (its sheet normal), projected onto the target's `(u, v)` axes. Degenerate and
    /// non-finite members tick nothing.
    pub fn cross_references(&self, sheet_idx: usize) -> Vec<CrossRef> {
        let Some(target) = self.sheets.get(sheet_idx) else {
            return Vec::new();
        };
        if !target.offset.is_finite() {
            return Vec::new();
        }
        let (tu, tv, _) = target.plane.basis();
        let mut refs = Vec::new();
        for (i, other) in self.sheets.iter().enumerate() {
            if i == sheet_idx || !other.offset.is_finite() {
                continue;
            }
            let (_, _, normal) = other.plane.basis();
            for m in &other.members {
                if !m.start.iter().chain(&m.end).all(|v| v.is_finite())
                    || !m.width.is_finite()
                    || !m.thickness.is_finite()
                {
                    continue;
                }
                let len = m.length();
                if !len.is_finite() || len < 1e-4 {
                    continue;
                }
                let a = other.to_local(m.start[0], m.start[1]);
                let b = other.to_local(m.end[0], m.end[1]);
                let (pa, da) = target.plane.project(a, target.offset);
                let (pb, db) = target.plane.project(b, target.offset);
                let margin = 0.5 * m.width.abs().max(m.thickness.abs()).max(0.02);
                if (da < -margin && db < -margin) || (da > margin && db > margin) {
                    continue;
                }
                let t = if (da - db).abs() > 1e-9 {
                    // Crossing parameter clamped to the segment: past the far tip for a
                    // near miss on one side, before the near tip on the other — both
                    // clamp to the tip nearest the plane.
                    (da / (da - db)).clamp(0.0, 1.0)
                } else if da.abs() <= db.abs() {
                    0.0
                } else {
                    1.0
                };
                let hit = [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
                // Cross-section axes in assembly local space: across the drawn length in
                // the member's sheet, and out of that sheet. Their extents on the target
                // plane are the tick box.
                let along = (b - a) / len;
                let across = normal.cross(along).normalize();
                let half_w = 0.5 * m.width.abs().max(0.04);
                let half_t = 0.5 * m.thickness.abs().max(0.04);
                let extent =
                    |axis: DVec3| half_w * across.dot(axis).abs() + half_t * normal.dot(axis).abs();
                refs.push(CrossRef {
                    at: hit,
                    half_u: extent(tu),
                    half_v: extent(tv),
                    sheet_name: other.name.clone(),
                });
            }
        }
        refs
    }
}
