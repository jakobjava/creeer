//! Primitive convex cell builders (`cell_box`, `cell_frustum`, `cell_lump`) and coplanar convex
//! cell coalescing for [`super::SolidBody`].

use super::MAX_VISUAL_CELLS;
use super::clip::{ConvexCell, ConvexFace, FaceSurface, SplitHalf, split_cell};
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Builds an axis-aligned box cell centered at `center` with half-extents `half`.
pub fn cell_box(center: DVec3, half: DVec3, surface: FaceSurface) -> Option<ConvexCell> {
    if half.min_element() <= 0.0 || !half.is_finite() {
        return None;
    }
    let vertices: Vec<DVec3> = [
        DVec3::new(-half.x, -half.y, -half.z),
        DVec3::new(half.x, -half.y, -half.z),
        DVec3::new(half.x, half.y, -half.z),
        DVec3::new(-half.x, half.y, -half.z),
        DVec3::new(-half.x, -half.y, half.z),
        DVec3::new(half.x, -half.y, half.z),
        DVec3::new(half.x, half.y, half.z),
        DVec3::new(-half.x, half.y, half.z),
    ]
    .into_iter()
    .map(|v| v + center)
    .collect();
    let specs: [(DVec3, [usize; 4]); 6] = [
        (DVec3::NEG_Z, [0, 3, 2, 1]),
        (DVec3::Z, [4, 5, 6, 7]),
        (DVec3::NEG_Y, [0, 1, 5, 4]),
        (DVec3::Y, [2, 3, 7, 6]),
        (DVec3::NEG_X, [0, 4, 7, 3]),
        (DVec3::X, [1, 2, 6, 5]),
    ];
    let faces = specs
        .into_iter()
        .map(|(normal, ring)| ConvexFace {
            normal,
            offset: normal.dot(vertices[ring[0]]),
            ring: ring.to_vec(),
            surface,
        })
        .collect();
    ConvexCell::from_mesh(vertices, faces)
}

/// Builds a sheared tapered frustum cell whose parallel caps lie perpendicular to `DVec3::Z`
/// (exact planar side quads even when `center1.xy != center0.xy`).
///
/// `r0`/`r1` are **area-equivalent radii** (m): the ring polygon is scaled
/// so its area is exactly `pi r^2`, the section of the round log the
/// frustum replaces. Vertices on the circle would inscribe the polygon
/// and silently drop `(1 - (n/2) sin(2 pi/n) / pi)` of the mass at
/// promotion (6.5% at 10 sides, H8 — the same equal-area convention as
/// `trees::felled::SQUARE` for trunk boxes). The price is shape: vertices
/// sit `1/sqrt(ratio) - 1` outside `r` (3.4% at 10 sides, 0.6% at 24)
/// and flats sag inside by the complementary amount.
pub fn cell_frustum(
    center0: DVec3,
    r0: f64,
    center1: DVec3,
    r1: f64,
    sides: u8,
    bark: bool,
) -> Option<ConvexCell> {
    let n = usize::from(sides.max(3));
    if !(r0 > 0.0 && r1 > 0.0 && center1.z > center0.z) {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let nf = n as f64;
    // Inscribed n-gon area at circumradius 1 is (n/2) sin(2 pi/n); scale
    // the vertices so the polygon area equals pi r^2 exactly.
    let scale = (std::f64::consts::PI / (0.5 * nf * det::sin(std::f64::consts::TAU / nf))).sqrt();
    let mut vertices = Vec::with_capacity(2 * n);
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let theta = std::f64::consts::TAU * (k as f64) / (n as f64);
        let dir = DVec3::new(det::cos(theta), det::sin(theta), 0.0);
        vertices.push(center0 + dir * (r0 * scale));
    }
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let theta = std::f64::consts::TAU * (k as f64) / (n as f64);
        let dir = DVec3::new(det::cos(theta), det::sin(theta), 0.0);
        vertices.push(center1 + dir * (r1 * scale));
    }
    let side_surf = if bark {
        FaceSurface::Bark
    } else {
        FaceSurface::CutWood
    };
    let mut faces = Vec::with_capacity(n + 2);
    faces.push(ConvexFace {
        normal: DVec3::NEG_Z,
        offset: -center0.z,
        ring: (0..n).rev().collect(),
        surface: FaceSurface::CutWood,
    });
    faces.push(ConvexFace {
        normal: DVec3::Z,
        offset: center1.z,
        ring: (n..2 * n).collect(),
        surface: FaceSurface::CutWood,
    });
    for k in 0..n {
        let next = (k + 1) % n;
        let ring = vec![k, next, n + next, n + k];
        let e1 = vertices[next] - vertices[k];
        let e2 = vertices[n + k] - vertices[k];
        let normal = e1.cross(e2).normalize_or_zero();
        if normal == DVec3::ZERO {
            return None;
        }
        faces.push(ConvexFace {
            normal,
            offset: normal.dot(vertices[k]),
            ring,
            surface: side_surf,
        });
    }
    ConvexCell::from_mesh(vertices, faces)
}

/// Builds a regular n-gon prism cell along local `Z`, centred at `center`
/// with cap planes `length` (m) apart and both caps perpendicular to `Z`:
/// the disc, rod and gear-blank pattern shape (G3.2 S5). `radius` is the
/// **area-equivalent radius** (m), exactly as in [`cell_frustum`]: the ring
/// polygon is scaled so its area is `pi * radius^2`, so the cell volume is
/// `pi * radius^2 * length` and a chunk pressed from it neither gains nor
/// loses matter (LAWS 3). This is a construction-time builder only: a solid
/// born as `SolidBody::from_cells(vec![cell_prism(..)])` persists as tagged
/// cells (the SOLI current-shape encoding since save v18), so no
/// `SolidBase::Prism` recipe variant and no save version are spent on it
/// (ADR-0056 addendum, G3.2 S5). The axis is local `Z`, as for the frustum;
/// the caller places the cell (translation/rotation into the host frame is
/// the caller's pose data until S2 wires hot sites).
pub fn cell_prism(
    center: DVec3,
    radius: f64,
    length: f64,
    sides: u8,
    surface: FaceSurface,
) -> Option<ConvexCell> {
    if !(radius > 0.0 && length > 0.0 && radius.is_finite() && length.is_finite()) {
        return None;
    }
    let half = DVec3::new(0.0, 0.0, length * 0.5);
    let mut cell = cell_frustum(center - half, radius, center + half, radius, sides, false)?;
    for face in &mut cell.faces {
        face.surface = surface;
    }
    Some(cell)
}

/// The bevel of a lump cell: the share whose cell volume is the
/// ellipsoid's. In half-extent units the cell is the unit cube cut by
/// `|u.x|+|u.y|+|u.z| <= s`, `s = 3·bevel` (aspect-free, so one `s`
/// serves every lump); its volume `(4/3)(s³ - 3(s-1)³)` equated to the
/// ellipsoid's `4π/3` gives `s³ - 3(s-1)³ = π`, s ≈ 1.5315 (Newton
/// from 1.5; the former arbitrary 0.78 made ~1.8× mass at promotion).
fn lump_bevel() -> f64 {
    let mut s = 1.5;
    for _ in 0..8 {
        let g = s * s * s - 3.0 * (s - 1.0) * (s - 1.0) * (s - 1.0) - std::f64::consts::PI;
        let gp = 3.0 * s * s - 9.0 * (s - 1.0) * (s - 1.0);
        s -= g / gp;
    }
    s / 3.0
}

/// A faceted 14-face lump cell inscribed in `half`, corners cut at
/// [`lump_bevel`] so its volume is the ellipsoid's at every aspect:
/// promoting a lump piece creates no mass (LAWS 3).
pub fn cell_lump(half: DVec3, surface: FaceSurface) -> Option<ConvexCell> {
    let mut cell = cell_box(DVec3::ZERO, half, surface)?;
    let bevel = lump_bevel();
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let n = DVec3::new(sx / half.x, sy / half.y, sz / half.z).normalize();
                let d = n.dot(DVec3::new(sx * half.x, sy * half.y, sz * half.z)) * bevel;
                let SplitHalf::Cell(kept) = split_cell(&cell, n, d, surface).0 else {
                    return None;
                };
                cell = kept;
            }
        }
    }
    Some(cell)
}

/// Opportunistically merges pairs of cells sharing an opposite coplanar face when their union is
/// strictly convex, keeping cell count compact after many overlapping cuts.
pub(super) fn coalesce_cells(cells: &mut Vec<ConvexCell>) {
    let mut i = 0;
    while i < cells.len() && cells.len() > MAX_VISUAL_CELLS {
        let mut one = false;
        for j in (i + 1)..cells.len() {
            if let Some(combined) = merged(&cells[i], &cells[j], but(cells, (i, j))) {
                cells[i] = combined;
                cells.remove(j);
                one = true;
                break;
            }
        }
        if !one {
            i += 1;
        }
    }
}

/// The two as one, if they are one to 10 µm and none of `others` that hangs on either lets go of it:
/// faces hold together to 1 µm, and a merge may move one farther. (A crumb under the last cut stood 9 µm
/// over it; merged with it the wood below stood over it too, and the tooth above came off whole.)
pub(super) fn merged<'a>(
    a: &ConvexCell,
    b: &ConvexCell,
    mut others: impl Iterator<Item = &'a ConvexCell>,
) -> Option<ConvexCell> {
    let whole = try_merge_convex(a, b)?;
    let on = |c: &ConvexCell, o: &ConvexCell| super::bonds::shared_face(c, o).is_some();
    let holds = |o: &ConvexCell| on(&whole, o) || !(on(a, o) || on(b, o));
    others.all(holds).then_some(whole)
}

/// All of `cells` but two.
pub(super) fn but(
    cells: &[ConvexCell],
    (a, b): (usize, usize),
) -> impl Iterator<Item = &ConvexCell> {
    let left = move |(k, c)| (k != a && k != b).then_some(c);
    cells.iter().enumerate().filter_map(left)
}

fn try_merge_convex(a: &ConvexCell, b: &ConvexCell) -> Option<ConvexCell> {
    if !a.overlaps_box(b.bounds.0, b.bounds.1, 1e-3) {
        return None;
    }
    let (fa_idx, fb_idx) = a.faces.iter().enumerate().find_map(|(ia, fa)| {
        b.faces.iter().enumerate().find_map(|(ib, fb)| {
            (fa.normal.dot(fb.normal) < -0.999 && (fa.offset + fb.offset).abs() < 1e-4)
                .then_some((ia, ib))
        })
    })?;
    let eps = 1e-5;
    let all_in = |cell: &ConvexCell, skip: usize, pts: &[DVec3]| {
        cell.faces
            .iter()
            .enumerate()
            .all(|(idx, f)| idx == skip || pts.iter().all(|&p| f.normal.dot(p) <= f.offset + eps))
    };
    if !all_in(a, fa_idx, &b.vertices) || !all_in(b, fb_idx, &a.vertices) {
        return None;
    }
    let mut pts = a.vertices.clone();
    pts.extend_from_slice(&b.vertices);
    let (hull, centroid) = creeer_physics::world::hull::Hull::new(&pts).ok()?;
    let verts: Vec<DVec3> = hull.vertices().iter().map(|&v| v + centroid).collect();
    let faces = hull
        .faces()
        .iter()
        .map(|hf| {
            let surface = a
                .faces
                .iter()
                .chain(&b.faces)
                .find(|of| {
                    of.normal.dot(hf.normal) > 0.99
                        && (of.offset - (hf.offset + hf.normal.dot(centroid))).abs() < 1e-3
                })
                .map_or(FaceSurface::CutWood, |of| of.surface);
            ConvexFace {
                normal: hf.normal,
                offset: hf.offset + hf.normal.dot(centroid),
                ring: hf.ring.clone(),
                surface,
            }
        })
        .collect();
    ConvexCell::from_mesh(verts, faces)
}
