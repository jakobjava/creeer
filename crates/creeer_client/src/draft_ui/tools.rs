//! 2D drafting snaps, geometry hit-testing, and part cross-section presets (ADR-0044).

use super::DraftPad;
use creeer_building::draft::{CrossRef, Guide, PlannedMember, Sheet};
use std::f64::consts::PI;

/// Which 2D drawing tool is active on the white paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DraftTool {
    #[default]
    Member,
    /// Straight-piece circle (regular `N`-gon of real members for arches, wheels, hubs, towers).
    Ring,
    /// Radial `N`-fold symmetry pen for drafting closed carveable cogs, cams, and wheels.
    Carve,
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

const fn preset(
    name: &'static str,
    edge_width: f64,
    edge_thickness: f64,
    default_edge: bool,
) -> PartPreset {
    PartPreset {
        name,
        edge_width,
        edge_thickness,
        default_edge,
    }
}

/// Buildable part presets shown in the drafting pad.
pub const PRESETS: &[PartPreset] = &[
    preset("stringer", 0.15, 0.075, true),
    preset("deck board", 0.15, 0.05, false),
    preset("sleeper", 0.15, 0.10, false),
    preset("handrail post", 0.10, 0.075, true),
    preset("handrail", 0.075, 0.05, true),
    preset("brace", 0.10, 0.038, true),
    preset("sill", 0.15, 0.15, true),
    preset("pole", 0.12, 0.12, true),
    preset("post", 0.10, 0.10, true),
    preset("rail", 0.06, 0.06, true),
];

/// Resolves a raw 2D cursor position `raw` (meters) using `snap`, `sheet`, `cross_refs`, optional
/// `anchor` (first click of a segment), and pixel-scaled `radius` (meters).
#[allow(clippy::too_many_arguments)]
pub fn snap_point(
    raw: [f64; 2],
    anchor: Option<[f64; 2]>,
    sheet: &Sheet,
    cross_refs: &[CrossRef],
    intersections: &[[f64; 2]],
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
        for pt in intersections {
            try_pt(*pt, SnapKind::Intersection);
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

    // A typed exact length is a person's number for a timber: finite and within a
    // building's reach (10 mm ..= 100 m). Rust's parser accepts `inf`, which the old
    // `l > 0.01` test passed straight into infinite member endpoints that could
    // then never be erased by hand.
    if let (Some(a), Some(len)) = (
        anchor,
        typed_len.filter(|&l| l.is_finite() && (0.01..=100.0).contains(&l)),
    ) {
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

/// The pad's revision-keyed snap caches: segment intersections are O(n²) to compute
/// and cross-references rescan every sheet, so recomputing them on every hover frame
/// froze the pad long before the physics on a large folio. Both are rebuilt only
/// when the folio revision (bumped by every mutation) or the active sheet changes.
#[derive(Debug, Default)]
pub(crate) struct PadCache {
    intersections_key: Option<(u64, usize)>,
    intersections: Vec<[f64; 2]>,
    cross_refs_key: Option<(u64, usize)>,
    cross_refs: Vec<CrossRef>,
}

impl DraftPad {
    /// The cached `(cross_refs, intersections)` for the active sheet at the current
    /// folio revision, rebuilt only on a mutation or sheet change. Returned by
    /// value (a copy of the cached vectors): the O(n) copy per frame is nothing
    /// against the O(n²) intersection recompute it replaces, and owning the
    /// result lets the canvas keep drawing while the pad mutates underneath.
    pub(super) fn snap_cache(&mut self) -> (Vec<CrossRef>, Vec<[f64; 2]>) {
        self.clamp_sheet();
        let key = (self.revision, self.active_sheet);
        if self.cache.cross_refs_key != Some(key) {
            self.cache.cross_refs = self.folio.cross_references(self.active_sheet);
            self.cache.cross_refs_key = Some(key);
        }
        if self.cache.intersections_key != Some(key) {
            self.cache.intersections = self
                .folio
                .sheets
                .get(self.active_sheet)
                .map_or_else(Vec::new, segment_intersections);
            self.cache.intersections_key = Some(key);
        }
        (
            self.cache.cross_refs.clone(),
            self.cache.intersections.clone(),
        )
    }
}

/// Finds the member closest to `pt` within `tol` (meters) plus half its drawn width.
pub fn hit_member(sheet: &Sheet, pt: [f64; 2], tol: f64) -> Option<usize> {
    sheet
        .members
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let d = point_to_segment(pt, m.start, m.end);
            // The drawn width's magnitude: a loaded drawing from before load
            // validation could carry a negative width, and the eraser must still
            // be able to find (and remove) such a member — a stroke the hand
            // cannot hit is a stroke it can never take back.
            let limit = 0.5 * m.width.abs() + tol;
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

/// Builds `sides` (clamped to `3..=64`) straight [`PlannedMember`] chords forming a circle of
/// `radius` around `centre`, starting from `start_angle` (rad).
pub fn ring_members(
    centre: [f64; 2],
    radius: f64,
    start_angle: f64,
    sides: usize,
    preset: PartPreset,
    on_edge: bool,
) -> Vec<PlannedMember> {
    let n = sides.clamp(3, 64);
    let (width, thickness) = preset.section(on_edge);
    let step = (2.0 * PI) / (n as f64);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let a0 = start_angle + (i as f64) * step;
        #[allow(clippy::cast_precision_loss)]
        let a1 = start_angle + ((i + 1) as f64) * step;
        let (s0, c0) = creeer_math::det::sin_cos(a0);
        let (s1, c1) = creeer_math::det::sin_cos(a1);
        out.push(PlannedMember {
            start: [centre[0] + c0 * radius, centre[1] + s0 * radius],
            end: [centre[0] + c1 * radius, centre[1] + s1 * radius],
            width,
            thickness,
            part_name: Some(preset.name.to_owned()),
            on_edge,
        });
    }
    out
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
