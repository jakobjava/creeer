//! Cohesive bonds between cells (ARCHITECTURE §1.3, ADR-0059): internal bonds derive from shared
//! cell faces — area (m²), centroid and normal (body-local) from opposing-face overlap, peak
//! traction `t_peak` (Pa) via Hankinson at the normal's grain angle, fracture energy `g_c` (J/m²)
//! lerping `g_split→g_cross` by `(n·grain)²`, `damage` (0 intact, 1 severed) from the severed set.
//! External bonds are stored truth in the spec; only type and codec live here. Derivation is a
//! deterministic function of the cells alone (pairs in index order, bonds sorted by `(a, b)`), so
//! the same cells and law derive bit-identical bonds on client and server (LAWS 10).

use super::SolidBody;
use super::clip::{ConvexCell, ConvexFace};
use creeer_materials::MatterLaw;
use creeer_math::det;
use creeer_math::glam::{DVec2, DVec3};
use std::collections::VecDeque;

/// Seam tolerance (m): split cells share their plane to ~1e-12 m, so 1 µm matches opposing faces
/// without bridging a real kerf (kerf floor in `ops.rs` stays above it).
const SEAM_EPS: f64 = 1e-6;
/// Per-bond strength scatter (ADR-0059): uniform in `[1−w, 1+w]`, `w = 2·CoV·√3` gives CoV exactly
/// `CoV`; CoV 0.25 is the middle of the Wood Handbook 16–34 % band (`2·0.25·√3 = 0.8660254…`).
pub(crate) const SCATTER_HALF_WIDTH: f64 = 0.866_025_403_784_438_6;

/// A body id in [`BondEnd::Body`]: the server's entity id value, mapped at that crate's boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(pub u32);

/// A solver node id in [`BondEnd::Node`] (physics node index at the boundary).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

/// One end of a [`Bond`]: a cell of this body, another body, the ground, or
/// a solver node. Id-sorted wherever traversal orders bonds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BondEnd {
    Cell(u16),
    Body(BodyId),
    Ground,
    Node(NodeId),
}

/// A cohesive bond (ARCHITECTURE §1.3). Internal bonds join two cells of one
/// body; external bonds join a body to the ground, a node, or another body.
#[derive(Clone, Debug, PartialEq)]
pub struct Bond {
    pub a: BondEnd,
    pub b: BondEnd,
    /// Shared-face area (m²); zero-area faces derive no bond.
    pub area: f64,
    /// Unit face normal, body-local for cell–cell bonds (from `a` to `b`).
    pub normal: DVec3,
    /// Face centroid (m), body-local for cell–cell bonds.
    pub centroid: DVec3,
    /// Peak cohesive traction (Pa): law tensile strength at the normal's grain angle, with scatter.
    pub t_peak: f64,
    /// Fracture energy for this face's crack system (J/m²).
    pub g_c: f64,
    /// 0 intact → 1 severed. W3-2 derives only these two states.
    pub damage: f64,
    /// Permanent micro-slip (m); always zero until softening lands.
    pub slip: DVec3,
    /// Anchor at end `a` in that end's solid-local frame (m); internal bonds: the centroid.
    pub a_at: DVec3,
    /// Anchor at end `b` in that end's solid-local frame (m); internal bonds: the centroid.
    pub b_at: DVec3,
    /// Mass riding the bond (kg), priced at its anchor; zero on internal bonds.
    pub carried_kg: f64,
    /// Aerodynamic reference area carried (m²), for wind load; zero on internal bonds.
    pub drag_area: f64,
}

/// One pair of faces sharing positive area on a common plane: the per-face statement of what
/// [`Bond`] aggregates per cell pair; the mesher culls exactly these, so drawn and bonded agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SharedFace {
    /// Cell and face indices of the pair's first face.
    pub cell_a: u16,
    pub face_a: u16,
    /// Cell and face indices of the pair's second face.
    pub cell_b: u16,
    pub face_b: u16,
    /// Overlap area (m²); always > 0.
    pub area: f64,
}

/// The deterministic scatter factor for one bond id (sorted cell pair):
/// splitmix64 of the id, mapped to [0, 1), spread over
/// `[1−w, 1+w]` with `w = SCATTER_HALF_WIDTH` (CoV 0.25; see the constant).
pub fn scatter_factor(key: (u16, u16)) -> f64 {
    let mut z = ((u64::from(key.0) << 32) | u64::from(key.1)).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    #[allow(clippy::cast_precision_loss)]
    let u = (z >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0);
    1.0 + (u - 0.5) * SCATTER_HALF_WIDTH
}

impl SolidBody {
    /// Marks the sorted cell pair severed (the `SolidCut::Sever` effect):
    /// no geometry changes; the pair's bonds derive `damage = 1` until the
    /// next geometric cut clears the set (cell indices are renumbered then).
    pub(super) fn note_severed(&mut self, a: u16, b: u16) {
        let key = if a <= b { (a, b) } else { (b, a) };
        self.severed.insert(key);
    }

    /// This solid's internal bonds under `law`, sorted by `(a, b)`.
    pub fn bonds(&self, law: &MatterLaw) -> Vec<Bond> {
        self.bonds_with_law(Some(law))
    }

    /// Internal bonds; with `law = None` the strengths are zero (no invented
    /// fallback, LAWS 2) and only the topology — which faces share area —
    /// is derived. Damage always reads the body's severed set.
    pub fn bonds_with_law(&self, law: Option<&MatterLaw>) -> Vec<Bond> {
        let cells = self.cells();
        let mut out = Vec::new();
        for i in 0..cells.len() {
            for j in (i + 1)..cells.len() {
                let Some((area, centroid, normal)) = shared_face(&cells[i], &cells[j]) else {
                    continue;
                };
                #[allow(clippy::cast_possible_truncation)]
                let key = (i as u16, j as u16);
                let (t_peak, g_c) = match law {
                    Some(law) => bond_strengths(law, self.grain, normal, key),
                    None => (0.0, 0.0),
                };
                out.push(Bond {
                    a: BondEnd::Cell(key.0),
                    b: BondEnd::Cell(key.1),
                    area,
                    normal,
                    centroid,
                    t_peak,
                    g_c,
                    damage: if self.severed.contains(&key) {
                        1.0
                    } else {
                        0.0
                    },
                    slip: DVec3::ZERO,
                    a_at: centroid,
                    b_at: centroid,
                    carried_kg: 0.0,
                    drag_area: 0.0,
                });
            }
        }
        out
    }

    /// Every pair of faces (one per cell) sharing positive area on a common
    /// plane, in cell-pair then face order: the derivation [`Bond`]s aggregate,
    /// exposed per face so presentation culls the same faces physics bonds.
    #[allow(clippy::cast_possible_truncation)]
    pub fn shared_face_pairs(&self) -> Vec<SharedFace> {
        let cells = self.cells();
        let mut out = Vec::new();
        for i in 0..cells.len() {
            for j in (i + 1)..cells.len() {
                let (a, b) = (&cells[i], &cells[j]);
                if !a.overlaps_box(b.bounds.0, b.bounds.1, SEAM_EPS) {
                    continue;
                }
                for (fi, fa) in a.faces.iter().enumerate() {
                    for (fj, fb) in b.faces.iter().enumerate() {
                        if fa.normal.dot(fb.normal) > -0.99
                            || (fa.offset + fb.offset).abs() > SEAM_EPS
                        {
                            continue;
                        }
                        if let Some((area, _)) = face_overlap(a, fa, b, fb) {
                            out.push(SharedFace {
                                cell_a: i as u16,
                                face_a: fi as u16,
                                cell_b: j as u16,
                                face_b: fj as u16,
                                area,
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Partitions this solid into bond-connected components (bonds with
    /// `damage < 1` link their cells). One piece returns the solid itself;
    /// fragments own their cells (rule b) and carry no severed set or
    /// external bonds (none exist in production yet).
    pub fn components(&self, law: &MatterLaw) -> Vec<SolidBody> {
        self.components_with_law(Some(law))
    }

    /// [`components`](Self::components) with an optional law (topology-only
    /// when `None`; see [`bonds_with_law`](Self::bonds_with_law)).
    pub fn components_with_law(&self, law: Option<&MatterLaw>) -> Vec<SolidBody> {
        let cells = self.cells();
        let n = cells.len();
        if n == 0 {
            return Vec::new();
        }
        let bonds = self.bonds_with_law(law);
        let groups = cell_groups(n, &bonds, &[]);
        if groups.len() <= 1 {
            return vec![self.clone()];
        }
        groups
            .into_iter()
            .map(|group| {
                let picked: Vec<ConvexCell> = group.iter().map(|&i| cells[i].clone()).collect();
                let inherited = super::marks::marks_in_cells(&picked, &self.marks);
                let mut frag =
                    SolidBody::from_cells(picked, self.material.clone(), self.density, self.grain);
                // Fragments keep the parent's pith axis (both sides of a sever ring
                // about the same axis); their recenter translates it with the cells.
                frag.pith = self.pith.clone();
                frag.heat = self.heat;
                // Halves keep alloy law inputs (item 1), like heat/marks.
                frag.alloy = self.alloy.clone();
                frag.cooling_rate_k_s = self.cooling_rate_k_s;
                // Marks inherit the same way: only those on this fragment's
                // own wood (parent frame; the recenter translates them).
                frag.marks = inherited;
                frag
            })
            .collect()
    }
}

/// Cell groups linked by intact bonds (`damage < 1`), excluding `extra`
/// pairs (the tick's in-progress severances). BFS from the lowest unvisited
/// cell, neighbours in bond order: deterministic cell order per fragment.
pub(super) fn cell_groups(n: usize, bonds: &[Bond], extra: &[(u16, u16)]) -> Vec<Vec<usize>> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for b in bonds {
        if b.damage >= 1.0 {
            continue;
        }
        let (BondEnd::Cell(x), BondEnd::Cell(y)) = (b.a, b.b) else {
            continue;
        };
        let key = (x.min(y), x.max(y));
        if extra.contains(&key) {
            continue;
        }
        let (x, y) = (usize::from(x), usize::from(y));
        if x < n && y < n {
            adj[x].push(y);
            adj[y].push(x);
        }
    }
    let mut visited = vec![false; n];
    let mut out = Vec::new();
    for start in 0..n {
        if visited[start] {
            continue;
        }
        let mut queue = VecDeque::new();
        let mut group = Vec::new();
        visited[start] = true;
        queue.push_back(start);
        while let Some(u) = queue.pop_front() {
            group.push(u);
            for &v in &adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    queue.push_back(v);
                }
            }
        }
        out.push(group);
    }
    out
}

/// `(t_peak, g_c)` for a face normal under `law`: Hankinson tension at the
/// normal's angle to the grain (isotropic: the parallel value), times the
/// bond's scatter factor; fracture energy lerping along-grain splitting to
/// across-grain opening by `(n·g)²` (isotropic: across value).
fn bond_strengths(
    law: &MatterLaw,
    grain: Option<DVec3>,
    normal: DVec3,
    key: (u16, u16),
) -> (f64, f64) {
    let scatter = scatter_factor(key);
    match grain {
        Some(g) => {
            let cos = normal.dot(g).abs().clamp(0.0, 1.0);
            let t_peak = law.tensile_at(det::acos(cos)) * scatter;
            let cos2 = cos * cos;
            (t_peak, law.g_split * (1.0 - cos2) + law.g_cross * cos2)
        }
        None => (law.f_t_par * scatter, law.g_cross),
    }
}

/// The shared face of two cells: opposing faces on a common plane whose 2D
/// polygons overlap with positive area, aggregated over all such face pairs
/// (area-weighted centroid and normal). `None` when no area is shared.
fn shared_face(a: &ConvexCell, b: &ConvexCell) -> Option<(f64, DVec3, DVec3)> {
    if !a.overlaps_box(b.bounds.0, b.bounds.1, SEAM_EPS) {
        return None;
    }
    let (mut area, mut cent, mut nrm) = (0.0, DVec3::ZERO, DVec3::ZERO);
    for fa in &a.faces {
        for fb in &b.faces {
            if fa.normal.dot(fb.normal) > -0.99 || (fa.offset + fb.offset).abs() > SEAM_EPS {
                continue;
            }
            if let Some((ar, c)) = face_overlap(a, fa, b, fb) {
                area += ar;
                cent += c * ar;
                nrm += fa.normal * ar;
            }
        }
    }
    if area > 0.0 {
        Some((area, cent / area, (nrm / area).normalize_or_zero()))
    } else {
        None
    }
}

/// The overlap of two opposing faces on a common plane: area (m², > 0) and
/// centroid (body-local, m). Both rings viewed from `fa`'s side: `fa`'s is CCW
/// (rings wind CCW from outside), `fb`'s is CW, hence reversed for the clip.
fn face_overlap(
    a: &ConvexCell,
    fa: &ConvexFace,
    b: &ConvexCell,
    fb: &ConvexFace,
) -> Option<(f64, DVec3)> {
    let n = fa.normal;
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    let origin = n * fa.offset;
    let proj = |cell: &ConvexCell, ring: &[usize]| -> Vec<DVec2> {
        ring.iter()
            .map(|&idx| {
                let r = cell.vertices[idx] - origin;
                DVec2::new(r.dot(u), r.dot(v))
            })
            .collect()
    };
    let poly_a = proj(a, &fa.ring);
    let mut poly_b = proj(b, &fb.ring);
    poly_b.reverse();
    let (ar, cen) = overlap_area_centroid(&poly_a, &poly_b)?;
    (ar > 0.0).then_some((ar, origin + u * cen.x + v * cen.y))
}

/// 2D Sutherland–Hodgman intersection of two CCW convex polygons: the area
/// (m²) and centroid (m) of the overlap, by the shoelace formulae.
fn overlap_area_centroid(subject: &[DVec2], clip: &[DVec2]) -> Option<(f64, DVec2)> {
    if subject.len() < 3 || clip.len() < 3 {
        return None;
    }
    let mut poly = subject.to_vec();
    let m = clip.len();
    for k in 0..m {
        if poly.is_empty() {
            return None;
        }
        let (p, q) = (clip[k], clip[(k + 1) % m]);
        let edge = q - p;
        let inside = |pt: DVec2| edge.perp_dot(pt - p) >= -1e-9;
        let mut out = Vec::with_capacity(poly.len() + 1);
        for i in 0..poly.len() {
            let (curr, prev) = (poly[i], poly[(i + poly.len() - 1) % poly.len()]);
            let (in_c, in_p) = (inside(curr), inside(prev));
            if in_c != in_p {
                let d_p = edge.perp_dot(prev - p);
                let d_c = edge.perp_dot(curr - p);
                let t = (d_p / (d_p - d_c)).clamp(0.0, 1.0);
                out.push(prev.lerp(curr, t));
            }
            if in_c {
                out.push(curr);
            }
        }
        poly = out;
    }
    if poly.len() < 3 {
        return None;
    }
    let (mut twice, mut cen) = (0.0, DVec2::ZERO);
    for k in 0..poly.len() {
        let (p, q) = (poly[k], poly[(k + 1) % poly.len()]);
        let cross = p.x * q.y - q.x * p.y;
        twice += cross;
        cen += (p + q) * cross;
    }
    if twice == 0.0 {
        return None;
    }
    // Signed area A = twice/2; centroid = Σ(p+q)·cross / (6A).
    Some((0.5 * twice.abs(), cen / (3.0 * twice)))
}
