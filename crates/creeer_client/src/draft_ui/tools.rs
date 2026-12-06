//! 2D drafting snaps, geometry hit-testing, and part cross-section presets (ADR-0044).

use creeer_building::draft::{CrossRef, Guide, PlannedMember, Sheet};
use std::f64::consts::PI;

/// Which 2D drawing tool is active on the white paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DraftTool {
    #[default]
    Member,
    Line,
    Circle,
    Select,
}

/// Which snapping helpers are enabled on the 2D paper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapSettings {
    /// Metric grid spacing in meters (`0.0` = off).
    pub grid_step: f64,
    /// Snap to endpoints, midpoints, and guide/member intersections.
    pub endpoints: bool,
    /// Snap drawing angle to 15° increments (and horizontal/vertical).
    pub angles: bool,
    /// Snap to cross-sheet intersection ticks from other sheets in the same Folio.
    pub cross_refs: bool,
}

impl Default for SnapSettings {
    fn default() -> Self {
        Self {
            grid_step: 0.10,
            endpoints: true,
            angles: true,
            cross_refs: true,
        }
    }
}

/// Visual indicator for which snap captured the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapKind {
    None,
    Grid,
    Endpoint,
    Midpoint,
    Intersection,
    CrossRef,
    Angle,
}

/// Standard timber cross-sections matching `data/kit.ron` (plus general sizes).
#[derive(Clone, Copy, Debug)]
pub struct PartPreset {
    pub name: &'static str,
    /// Height when on edge (m).
    pub edge_width: f64,
    /// Thickness when on edge (m).
    pub edge_thickness: f64,
    /// Default orientation.
    pub default_edge: bool,
}

impl PartPreset {
    /// Returns `(in_plane_width, out_of_plane_thickness)` for the given `on_edge` flag.
    pub const fn section(self, on_edge: bool) -> (f64, f64) {
        if on_edge {
            (self.edge_width, self.edge_thickness)
        } else {
            (self.edge_thickness, self.edge_width)
        }
    }
}

/// Buildable part presets shown in the drafting toolbar.
pub const PRESETS: &[PartPreset] = &[
    PartPreset {
        name: "stringer",
        edge_width: 0.15,
        edge_thickness: 0.075,
        default_edge: true,
    },
    PartPreset {
        name: "deck board",
        edge_width: 0.15,
        edge_thickness: 0.05,
        default_edge: false,
    },
    PartPreset {
        name: "sleeper",
        edge_width: 0.15,
        edge_thickness: 0.10,
        default_edge: false,
    },
    PartPreset {
        name: "handrail post",
        edge_width: 0.10,
        edge_thickness: 0.075,
        default_edge: true,
    },
    PartPreset {
        name: "handrail",
        edge_width: 0.075,
        edge_thickness: 0.05,
        default_edge: true,
    },
    PartPreset {
        name: "brace",
        edge_width: 0.10,
        edge_thickness: 0.038,
        default_edge: true,
    },
    PartPreset {
        name: "sill",
        edge_width: 0.15,
        edge_thickness: 0.15,
        default_edge: true,
    },
    PartPreset {
        name: "pole",
        edge_width: 0.12,
        edge_thickness: 0.12,
        default_edge: true,
    },
    PartPreset {
        name: "post",
        edge_width: 0.10,
        edge_thickness: 0.10,
        default_edge: true,
    },
    PartPreset {
        name: "rail",
        edge_width: 0.06,
        edge_thickness: 0.06,
        default_edge: true,
    },
];

/// Resolves a raw 2D cursor position `raw` (meters) using `snap`, `sheet`, `cross_refs`, optional
/// `anchor` (first click of a segment), and pixel-scaled `radius` (meters).
pub fn snap_point(
    raw: [f64; 2],
    anchor: Option<[f64; 2]>,
    sheet: &Sheet,
    cross_refs: &[CrossRef],
    snap: SnapSettings,
    radius: f64,
    typed_len: Option<f64>,
) -> ([f64; 2], SnapKind) {
    let mut best = (raw, SnapKind::None, radius);
    let mut try_pt = |pt: [f64; 2], kind: SnapKind| {
        let d = dist(raw, pt);
        if d < best.2 {
            best = (pt, kind, d);
        }
    };

    if snap.cross_refs {
        for r in cross_refs {
            try_pt(r.at, SnapKind::CrossRef);
        }
    }
    if snap.endpoints {
        for m in &sheet.members {
            try_pt(m.start, SnapKind::Endpoint);
            try_pt(m.end, SnapKind::Endpoint);
            try_pt(m.midpoint(), SnapKind::Midpoint);
        }
        for g in &sheet.guides {
            match *g {
                Guide::Line { a, b } => {
                    try_pt(a, SnapKind::Endpoint);
                    try_pt(b, SnapKind::Endpoint);
                    try_pt(
                        [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])],
                        SnapKind::Midpoint,
                    );
                }
                Guide::Circle { centre, .. } => try_pt(centre, SnapKind::Endpoint),
            }
        }
        for pt in segment_intersections(sheet) {
            try_pt(pt, SnapKind::Intersection);
        }
    }

    let (mut pt, mut kind) = (best.0, best.1);
    if kind == SnapKind::None {
        if let Some(a) = anchor
            && snap.angles
        {
            let du = raw[0] - a[0];
            let dv = raw[1] - a[1];
            let len = creeer_math::det::hypot(du, dv);
            if len > 1e-4 {
                let step = PI / 12.0; // 15°
                let angle = (creeer_math::det::atan2(dv, du) / step).round() * step;
                let snapped_len = if snap.grid_step > 0.0 {
                    (len / snap.grid_step).round() * snap.grid_step
                } else {
                    len
                };
                let (s, c) = creeer_math::det::sin_cos(angle);
                pt = [a[0] + c * snapped_len, a[1] + s * snapped_len];
                kind = SnapKind::Angle;
            }
        } else if snap.grid_step > 0.0 {
            let g = snap.grid_step;
            pt = [(raw[0] / g).round() * g, (raw[1] / g).round() * g];
            kind = SnapKind::Grid;
        }
    }

    if let (Some(a), Some(len)) = (anchor, typed_len.filter(|&l| l > 0.01)) {
        let du = pt[0] - a[0];
        let dv = pt[1] - a[1];
        let d = creeer_math::det::hypot(du, dv);
        let (ux, uy) = if d > 1e-6 {
            (du / d, dv / d)
        } else {
            (1.0, 0.0)
        };
        pt = [a[0] + ux * len, a[1] + uy * len];
    }
    (pt, kind)
}

/// Finds the member closest to `pt` within `tol` (meters) plus half its drawn width.
pub fn hit_member(sheet: &Sheet, pt: [f64; 2], tol: f64) -> Option<usize> {
    sheet
        .members
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let d = point_to_segment(pt, m.start, m.end);
            let limit = 0.5 * m.width + tol;
            (d <= limit).then_some((i, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Finds the construction guide closest to `pt` within `tol` (meters).
pub fn hit_guide(sheet: &Sheet, pt: [f64; 2], tol: f64) -> Option<usize> {
    sheet
        .guides
        .iter()
        .enumerate()
        .filter_map(|(i, g)| {
            let d = match *g {
                Guide::Line { a, b } => point_to_segment(pt, a, b),
                Guide::Circle { centre, radius } => (dist(pt, centre) - radius).abs(),
            };
            (d <= tol).then_some((i, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Euclidean distance between two 2D points.
pub fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    creeer_math::det::hypot(b[0] - a[0], b[1] - a[1])
}

/// Distance from `p` to the finite line segment `a..b`.
pub fn point_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-12 {
        return dist(p, a);
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0);
    dist(p, [a[0] + dx * t, a[1] + dy * t])
}

fn segment_intersections(sheet: &Sheet) -> Vec<[f64; 2]> {
    let mut segs: Vec<([f64; 2], [f64; 2])> = sheet
        .members
        .iter()
        .map(|m: &PlannedMember| (m.start, m.end))
        .collect();
    for g in &sheet.guides {
        if let Guide::Line { a, b } = *g {
            segs.push((a, b));
        }
    }
    let mut out = Vec::new();
    for i in 0..segs.len() {
        for j in (i + 1)..segs.len() {
            if let Some(p) = intersect(segs[i].0, segs[i].1, segs[j].0, segs[j].1) {
                out.push(p);
            }
        }
    }
    out
}

fn intersect(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> Option<[f64; 2]> {
    let (r0, r1) = (b[0] - a[0], b[1] - a[1]);
    let (s0, s1) = (d[0] - c[0], d[1] - c[1]);
    let denom = r0 * s1 - r1 * s0;
    if denom.abs() < 1e-9 {
        return None;
    }
    let (q0, q1) = (c[0] - a[0], c[1] - a[1]);
    let t = (q0 * s1 - q1 * s0) / denom;
    let u = (q0 * r1 - q1 * r0) / denom;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some([a[0] + t * r0, a[1] + t * r1])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_building::draft::SheetPlane;

    #[test]
    fn snap_prioritises_endpoints_and_angles() {
        let mut sheet = Sheet::new("Test", SheetPlane::Side, 0.0);
        sheet.members.push(PlannedMember {
            start: [0.0, 0.0],
            end: [2.0, 0.0],
            width: 0.15,
            thickness: 0.075,
            part_name: None,
            on_edge: true,
        });
        let (pt, kind) = snap_point(
            [1.98, 0.02],
            None,
            &sheet,
            &[],
            SnapSettings::default(),
            0.08,
            None,
        );
        assert_eq!(kind, SnapKind::Endpoint);
        assert!(dist(pt, [2.0, 0.0]) < 1e-9);

        let (pt2, kind2) = snap_point(
            [1.0, 0.95],
            Some([0.0, 0.0]),
            &sheet,
            &[],
            SnapSettings::default(),
            0.08,
            Some(2.0),
        );
        assert_eq!(kind2, SnapKind::Angle);
        assert!((dist(pt2, [0.0, 0.0]) - 2.0).abs() < 1e-6);
        assert!((pt2[0] - pt2[1]).abs() < 1e-6);
    }
}
