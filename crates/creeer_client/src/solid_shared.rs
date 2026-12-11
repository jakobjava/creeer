//! Faces two cells of one solid share (`solid_meshes.rs`): a shared face is the
//! internal bond face between neighbouring cells (ARCHITECTURE §1), never a
//! surface, so the mesher does not draw it. Every stem recipe tags both caps of
//! every frustum cell `CutWood`; without this rule the mesher drew those caps at
//! every ring boundary, showing as end-grain rings wherever the bark tube was
//! open (foot, seam, notch interior).

use creeer_math::glam::{DVec2, DVec3};
use creeer_sim::solid::{ConvexCell, ConvexFace, SolidBody};
use std::collections::BTreeMap;

/// Which faces of `solid`'s cells (per cell, per face) another cell shares:
/// coplanar (same plane offset, opposite unit normals) and overlapping (the
/// overlap covers at least 99% of the smaller face, so a face that only partly
/// touches a neighbour — its remainder a real surface — still draws). Faces in
/// different solids are never compared: severed pieces mesh in their own calls,
/// where their cut faces are exterior by construction.
pub(crate) fn shared_faces(solid: &SolidBody) -> Vec<Vec<bool>> {
    struct FaceRef {
        cell: usize,
        index: usize,
        normal: DVec3,
        offset: f64,
    }
    let cells = solid.cells();
    let mut internal: Vec<Vec<bool>> = cells.iter().map(|c| vec![false; c.faces.len()]).collect();
    let mut faces: Vec<FaceRef> = Vec::new();
    let mut buckets: BTreeMap<(i64, i64, i64, i64), Vec<usize>> = BTreeMap::new();
    for (ci, cell) in cells.iter().enumerate() {
        for (fi, face) in cell.faces.iter().enumerate() {
            if face.ring.len() < 3 {
                continue;
            }
            let Some(normal) = face.normal.try_normalize() else {
                continue;
            };
            let offset = normal.dot(cell.vertices[face.ring[0]]);
            buckets
                .entry(bucket_of(normal, offset))
                .or_default()
                .push(faces.len());
            faces.push(FaceRef {
                cell: ci,
                index: fi,
                normal,
                offset,
            });
        }
    }
    for (i, a) in faces.iter().enumerate() {
        let (kx, ky, kz, ko) = bucket_of(a.normal, a.offset);
        for dx in -1i64..=1 {
            for dy in -1i64..=1 {
                for dz in -1i64..=1 {
                    for do_ in -1i64..=1 {
                        let Some(js) = buckets.get(&(kx + dx, ky + dy, kz + dz, ko + do_)) else {
                            continue;
                        };
                        for &j in js {
                            if j <= i {
                                continue;
                            }
                            let b = &faces[j];
                            if b.cell == a.cell
                                || a.normal.dot(b.normal) > -0.999
                                || (a.offset + b.offset).abs() > 1e-4
                            {
                                continue;
                            }
                            let (ca, cb) = (&cells[a.cell], &cells[b.cell]);
                            let (fa, fb) = (&ca.faces[a.index], &cb.faces[b.index]);
                            let overlap = overlap_area(ca, fa, cb, fb);
                            let smaller = ca.face_area(a.index).min(cb.face_area(b.index));
                            if overlap > 1e-12 && overlap >= 0.99 * smaller {
                                internal[a.cell][a.index] = true;
                                internal[b.cell][b.index] = true;
                            }
                        }
                    }
                }
            }
        }
    }
    internal
}

/// The bucket of an undirected plane: the sign-canonical normal (its largest
/// component positive) and offset, floored to 0.05 in each normal component
/// (the -0.999 pairing tolerance is ~0.045 wide) and 10^-4 m in offset (the
/// pairing tolerance); neighbours ±1 are searched, covering every pairing.
#[allow(clippy::cast_possible_truncation)]
fn bucket_of(normal: DVec3, offset: f64) -> (i64, i64, i64, i64) {
    let s = if normal.x.abs() >= normal.y.abs() && normal.x.abs() >= normal.z.abs() {
        normal.x.signum()
    } else if normal.y.abs() >= normal.z.abs() {
        normal.y.signum()
    } else {
        normal.z.signum()
    };
    let (nx, ny, nz, no) = (normal.x * s, normal.y * s, normal.z * s, offset * s);
    (
        (nx / 0.05).floor() as i64,
        (ny / 0.05).floor() as i64,
        (nz / 0.05).floor() as i64,
        (no / 1e-4).floor() as i64,
    )
}

/// The area (m²) of overlap of two coplanar convex face rings: project both to
/// the first face's plane and clip the first by the second (Sutherland–Hodgman;
/// the clip ring is convex, wound counter-clockwise in the projection).
fn overlap_area(a_cell: &ConvexCell, a: &ConvexFace, b_cell: &ConvexCell, b: &ConvexFace) -> f64 {
    let n = a.normal.normalize_or(DVec3::Z);
    let axis = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let u = axis.cross(n).normalize_or(DVec3::X);
    let v = n.cross(u);
    let project = |cell: &ConvexCell, face: &ConvexFace| -> Vec<DVec2> {
        face.ring
            .iter()
            .map(|&vi| {
                let p = cell.vertices[vi];
                DVec2::new(p.dot(u), p.dot(v))
            })
            .collect()
    };
    let mut clip = project(b_cell, b);
    if signed_area(&clip) < 0.0 {
        clip.reverse();
    }
    let mut poly = project(a_cell, a);
    for k in 0..clip.len() {
        if poly.is_empty() {
            return 0.0;
        }
        let (p, q) = (clip[k], clip[(k + 1) % clip.len()]);
        let edge = q - p;
        let mut next = Vec::with_capacity(poly.len() + 1);
        for m in 0..poly.len() {
            let cur = poly[m];
            let prv = poly[(m + poly.len() - 1) % poly.len()];
            let (dc, dp) = (cross(edge, cur - p), cross(edge, prv - p));
            match (dc >= -1e-12, dp >= -1e-12) {
                (true, true) => next.push(cur),
                (true, false) => {
                    next.push(crossing(prv, cur, dp, dc));
                    next.push(cur);
                }
                (false, true) => next.push(crossing(prv, cur, dp, dc)),
                (false, false) => {}
            }
        }
        poly = next;
    }
    signed_area(&poly).abs()
}

fn crossing(prv: DVec2, cur: DVec2, dp: f64, dc: f64) -> DVec2 {
    let t = dp / (dp - dc);
    prv.lerp(cur, t)
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

fn signed_area(poly: &[DVec2]) -> f64 {
    poly.iter()
        .enumerate()
        .map(|(k, p)| {
            let q = poly[(k + 1) % poly.len()];
            p.x * q.y - q.x * p.y
        })
        .sum::<f64>()
        * 0.5
}
