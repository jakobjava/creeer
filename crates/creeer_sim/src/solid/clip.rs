//! Exact `f64` convex polyhedron representation, construction, Sutherland–Hodgman half-space
//! clipping, mass/inertia integration, and analytical raycasting (`docs/adr/0046-unified-solid-interactions.md`).

use creeer_math::det;
use creeer_math::glam::{DMat3, DVec3};
use std::collections::BTreeMap;

/// Minimum cell volume kept after clipping (m³): `0.5 cm³` (~8 mm cube), culling sliver dust; and
/// after a cut that says where it goes to a hair, a hand's saw or knife (ADR-0150): 1 mm³.
pub const MIN_CELL_VOL: f64 = 5e-7;
pub(super) const CRUMB_VOL: f64 = 1e-9;
/// Relative plane classification tolerance.
const PLANE_EPS: f64 = 1e-9;

/// What kind of surface a face exposes: drives rendering grain and bark-peeling behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceSurface {
    /// Natural outer bark (peelable with an edged tool).
    Bark,
    /// Freshly cut, sawn, or debarked wood.
    CutWood,
    /// Along-grain split (cleaved) wood: fibres exposed, end grain at its
    /// rim — drawn/routed as cut wood but told apart, since a split face
    /// guides the next blow and shows end grain (one-tree-look).
    Split,
    /// Fresh brittle-stone fracture face (a flake's scar).
    Flaked,
    /// Unmodified stone, metal, or generic exterior.
    Natural,
}

/// One planar convex polygon face of a [`ConvexCell`].
#[derive(Clone, Debug, PartialEq)]
pub struct ConvexFace {
    /// Outward unit normal.
    pub normal: DVec3,
    /// Plane offset `normal · x` on the face (m).
    pub offset: f64,
    /// Vertex indices in counter-clockwise order viewed from outside.
    pub ring: Vec<usize>,
    /// Exposed surface type.
    pub surface: FaceSurface,
}

/// A single convex polyhedron in body-local coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvexCell {
    pub vertices: Vec<DVec3>,
    pub faces: Vec<ConvexFace>,
    pub volume: f64,
    pub centroid: DVec3,
    pub bounds: (DVec3, DVec3),
}

impl ConvexCell {
    /// As [`Self::of_mesh`], and none below [`MIN_CELL_VOL`].
    pub fn from_mesh(vertices: Vec<DVec3>, faces: Vec<ConvexFace>) -> Option<Self> {
        Self::of_mesh(vertices, faces).filter(|c| c.volume >= MIN_CELL_VOL)
    }

    /// Computes exact volume, centroid, and AABB from `vertices` and `faces`: none if degenerate.
    pub(super) fn of_mesh(vertices: Vec<DVec3>, faces: Vec<ConvexFace>) -> Option<Self> {
        if vertices.len() < 4 || faces.len() < 4 {
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        let inner = vertices.iter().copied().sum::<DVec3>() / vertices.len() as f64;
        let (mut vol, mut moment) = (0.0, DVec3::ZERO);
        for f in &faces {
            if f.ring.len() < 3 {
                return None;
            }
            let p0 = vertices[f.ring[0]] - inner;
            for k in 1..f.ring.len() - 1 {
                let (p1, p2) = (vertices[f.ring[k]] - inner, vertices[f.ring[k + 1]] - inner);
                let det = p0.dot(p1.cross(p2));
                vol += det / 6.0;
                moment += (p0 + p1 + p2) * (det / 24.0);
            }
        }
        if !vol.is_finite() || vol < CRUMB_VOL {
            return None;
        }
        let centroid = inner + moment / vol;
        let (lo, hi) = vertices.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), &v| (lo.min(v), hi.max(v)),
        );
        Some(Self {
            vertices,
            faces,
            volume: vol,
            centroid,
            bounds: (lo, hi),
        })
    }

    /// Exact rotational inertia tensor (kg·m²) about `about` for uniform `density` (kg/m³).
    pub fn inertia_about(&self, density: f64, about: DVec3) -> DMat3 {
        let mut second = DMat3::ZERO;
        let outer = |v: DVec3| DMat3::from_cols(v * v.x, v * v.y, v * v.z);
        for f in &self.faces {
            let p0 = self.vertices[f.ring[0]] - about;
            for k in 1..f.ring.len() - 1 {
                let p1 = self.vertices[f.ring[k]] - about;
                let p2 = self.vertices[f.ring[k + 1]] - about;
                let det = p0.dot(p1.cross(p2));
                second += (outer(p0) + outer(p1) + outer(p2) + outer(p0 + p1 + p2)) * (det / 120.0);
            }
        }
        let trace = second.x_axis.x + second.y_axis.y + second.z_axis.z;
        (DMat3::IDENTITY * trace - second) * density
    }

    /// Exact surface area of face `index` (m²).
    pub fn face_area(&self, index: usize) -> f64 {
        let f = &self.faces[index];
        if f.ring.len() < 3 {
            return 0.0;
        }
        let p0 = self.vertices[f.ring[0]];
        let mut sum = DVec3::ZERO;
        for k in 1..f.ring.len() - 1 {
            let e1 = self.vertices[f.ring[k]] - p0;
            let e2 = self.vertices[f.ring[k + 1]] - p0;
            sum += e1.cross(e2);
        }
        0.5 * sum.dot(f.normal).max(0.0)
    }

    /// Exact ray intersection against this convex cell (Kay–Kajiya half-space slabs).
    /// Returns `(t_hit, outward_normal, surface)` for `0 <= t_hit <= max_t`.
    /// An origin strictly inside the cell (or a zero direction) has no
    /// surface hit: every entering plane then lies at `t < 0`, so no
    /// face registers (M8). An origin exactly on the surface going in
    /// registers at `t = 0`.
    pub fn raycast(
        &self,
        origin: DVec3,
        dir: DVec3,
        max_t: f64,
    ) -> Option<(f64, DVec3, FaceSurface)> {
        if dir.length_squared() <= 0.0 {
            return None;
        }
        let mut t_enter = 0.0f64;
        let mut t_exit = max_t;
        let mut hit_face: Option<usize> = None;
        for (i, f) in self.faces.iter().enumerate() {
            let num = f.offset - f.normal.dot(origin);
            let den = f.normal.dot(dir);
            if den.abs() < 1e-12 {
                if num < 0.0 {
                    return None;
                }
            } else {
                let t = num / den;
                if den < 0.0 {
                    if t >= t_enter {
                        t_enter = t;
                        hit_face = Some(i);
                    }
                } else if t < t_exit {
                    t_exit = t;
                }
                if t_enter > t_exit {
                    return None;
                }
            }
        }
        let f = &self.faces[hit_face?];
        Some((t_enter, f.normal, f.surface))
    }

    /// Whether this cell's AABB overlaps `(lo, hi)` within `pad`.
    pub fn overlaps_box(&self, lo: DVec3, hi: DVec3, pad: f64) -> bool {
        let (a_lo, a_hi) = self.bounds;
        a_lo.x <= hi.x + pad
            && a_hi.x >= lo.x - pad
            && a_lo.y <= hi.y + pad
            && a_hi.y >= lo.y - pad
            && a_lo.z <= hi.z + pad
            && a_hi.z >= lo.z - pad
    }
}

/// One side of a plane split, told apart from its neighbours because the
/// callers must not confuse them (C3/C4): `Empty` is genuinely disjoint
/// (no vertex on that side), `Culled` is a real piece below
/// [`MIN_CELL_VOL`] (or degenerate) that clipping dropped as dust — its
/// volume still leaves as chips, so the complement must be kept.
#[derive(Clone, Debug, PartialEq)]
pub enum SplitHalf {
    Cell(ConvexCell),
    Empty,
    Culled,
}

/// Splits convex polyhedron `cell` by plane `normal · x = offset`.
/// Returns `(neg, pos)` where `neg` satisfies `normal · x <= offset` and `pos` satisfies
/// `normal · x >= offset`. New cap faces receive `cut_surface`.
/// Nothing but crumbs is culled.
pub(super) fn split_fine(
    cell: &ConvexCell,
    normal: DVec3,
    offset: f64,
    cut_surface: FaceSurface,
) -> (SplitHalf, SplitHalf) {
    let scale = (cell.bounds.1 - cell.bounds.0).length().max(1e-3);
    let eps = PLANE_EPS * scale;
    let dists: Vec<f64> = cell
        .vertices
        .iter()
        .map(|v| normal.dot(*v) - offset)
        .collect();
    let any_pos = dists.iter().any(|&d| d > eps);
    let any_neg = dists.iter().any(|&d| d < -eps);
    if !any_pos {
        return (SplitHalf::Cell(cell.clone()), SplitHalf::Empty);
    }
    if !any_neg {
        return (SplitHalf::Empty, SplitHalf::Cell(cell.clone()));
    }
    let half =
        |n: DVec3, d: f64, neg: bool| match build_half(cell, &dists, eps, n, d, cut_surface, neg) {
            Some(c) => SplitHalf::Cell(c),
            None => SplitHalf::Culled,
        };
    (half(normal, offset, true), half(-normal, -offset, false))
}

/// As [`split_fine`], a half under [`MIN_CELL_VOL`] culled.
pub fn split_cell(
    cell: &ConvexCell,
    normal: DVec3,
    offset: f64,
    cut_surface: FaceSurface,
) -> (SplitHalf, SplitHalf) {
    let whole = |h: &SplitHalf| matches!(h, SplitHalf::Empty);
    let (neg, pos) = split_fine(cell, normal, offset, cut_surface);
    if whole(&neg) || whole(&pos) {
        return (neg, pos);
    }
    let cull = |h: SplitHalf| match h {
        SplitHalf::Cell(c) if c.volume < MIN_CELL_VOL => SplitHalf::Culled,
        h => h,
    };
    (cull(neg), cull(pos))
}

/// Constructs one side (`keep_neg`: `d <= eps`, else `d >= -eps`) of a plane split.
fn build_half(
    cell: &ConvexCell,
    dists: &[f64],
    eps: f64,
    cap_normal: DVec3,
    cap_offset: f64,
    cut_surface: FaceSurface,
    keep_neg: bool,
) -> Option<ConvexCell> {
    let mut verts: Vec<DVec3> = Vec::with_capacity(cell.vertices.len() + 8);
    let mut orig_map: Vec<Option<usize>> = vec![None; cell.vertices.len()];
    let mut edge_map: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut cap_indices: Vec<usize> = Vec::new();
    let mut faces: Vec<ConvexFace> = Vec::with_capacity(cell.faces.len() + 1);

    let side = |d: f64| -> i8 {
        let s = if keep_neg { d } else { -d };
        if s < -eps {
            -1
        } else if s > eps {
            1
        } else {
            0
        }
    };

    let get_orig = |v: usize, orig_map: &mut [Option<usize>], verts: &mut Vec<DVec3>| -> usize {
        if let Some(idx) = orig_map[v] {
            idx
        } else {
            let idx = verts.len();
            verts.push(cell.vertices[v]);
            orig_map[v] = Some(idx);
            idx
        }
    };

    let get_cross = |a: usize,
                     b: usize,
                     edge_map: &mut BTreeMap<(usize, usize), usize>,
                     verts: &mut Vec<DVec3>|
     -> usize {
        let key = (a.min(b), a.max(b));
        if let Some(&idx) = edge_map.get(&key) {
            return idx;
        }
        let (da, db) = (dists[key.0], dists[key.1]);
        let t = (da / (da - db)).clamp(0.0, 1.0);
        let p = cell.vertices[key.0].lerp(cell.vertices[key.1], t);
        let idx = verts.len();
        verts.push(p);
        edge_map.insert(key, idx);
        idx
    };

    for f in &cell.faces {
        let len = f.ring.len();
        let mut ring: Vec<usize> = Vec::with_capacity(len + 1);
        for k in 0..len {
            let (a, b) = (f.ring[k], f.ring[(k + 1) % len]);
            let (sa, sb) = (side(dists[a]), side(dists[b]));
            if sa <= 0 {
                let idx = get_orig(a, &mut orig_map, &mut verts);
                push_unique(&mut ring, idx);
                if sa == 0 && !cap_indices.contains(&idx) {
                    cap_indices.push(idx);
                }
            }
            if (sa < 0 && sb > 0) || (sa > 0 && sb < 0) {
                let idx = get_cross(a, b, &mut edge_map, &mut verts);
                push_unique(&mut ring, idx);
                if !cap_indices.contains(&idx) {
                    cap_indices.push(idx);
                }
            }
        }
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() >= 3 && polygon_area(&verts, &ring, f.normal) > 1e-10 {
            faces.push(ConvexFace {
                normal: f.normal,
                offset: f.offset,
                ring,
                surface: f.surface,
            });
        }
    }

    if cap_indices.len() >= 3 {
        let ring = sort_cap_ring(&verts, &cap_indices, cap_normal);
        if ring.len() >= 3 && polygon_area(&verts, &ring, cap_normal) > 1e-10 {
            faces.push(ConvexFace {
                normal: cap_normal,
                offset: cap_offset,
                ring,
                surface: cut_surface,
            });
        }
    }
    ConvexCell::of_mesh(verts, faces)
}

fn push_unique(ring: &mut Vec<usize>, idx: usize) {
    if ring.last() != Some(&idx) {
        ring.push(idx);
    }
}

fn polygon_area(verts: &[DVec3], ring: &[usize], normal: DVec3) -> f64 {
    let p0 = verts[ring[0]];
    let mut sum = DVec3::ZERO;
    for k in 1..ring.len() - 1 {
        sum += (verts[ring[k]] - p0).cross(verts[ring[k + 1]] - p0);
    }
    0.5 * sum.dot(normal)
}

/// Orders `indices` counter-clockwise when viewed from `+normal`.
fn sort_cap_ring(verts: &[DVec3], indices: &[usize], normal: DVec3) -> Vec<usize> {
    #[allow(clippy::cast_precision_loss)]
    let center = indices.iter().map(|&i| verts[i]).sum::<DVec3>() / indices.len() as f64;
    let u = normal.any_orthonormal_vector();
    let v = normal.cross(u);
    let mut keyed: Vec<(f64, usize)> = indices
        .iter()
        .map(|&i| {
            let rel = verts[i] - center;
            (det::atan2(rel.dot(v), rel.dot(u)), i)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut ring: Vec<usize> = Vec::with_capacity(keyed.len());
    for (_, idx) in keyed {
        if let Some(&prev) = ring.last()
            && verts[prev].distance_squared(verts[idx]) < 1e-14
        {
            continue;
        }
        ring.push(idx);
    }
    if ring.len() > 1 && verts[ring[0]].distance_squared(verts[*ring.last().unwrap()]) < 1e-14 {
        ring.pop();
    }
    ring
}
