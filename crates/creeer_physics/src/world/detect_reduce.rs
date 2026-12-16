//! Contact reduction for many-hull bodies (ADR-0119, phase 2b): the flush faces of one body
//! pressing on one fixed surface become one patch.
//!
//! A carved piece is many convex hulls, and a face of each rests on the bench: hundreds of
//! patches (four contacts each, a Patch built per face) for what is one flat support. The
//! flush faces (same normal, same plane on both sides) are replaced by one patch whose
//! domain is the convex hull of their polygons: the support polygon every engine reduces a
//! manifold to (Box2D, Bullet, Jolt keep at most four points of it). For a rigid body the
//! contacts that carry load are the polygon's corners, which are corners of the original
//! faces, so the support is exactly the same; only the pressure integral of a body held in
//! a structure's matrix sees the bridged hollows (bores, kerfs) as pressing, which is
//! recorded in the ADR. Faces on curved ground, with a measured depth, a bump or a facing
//! are left alone, as is any cluster under [`MIN_FACES`] faces, so a plain box or a
//! three-piece body behaves as before.

use super::detect::Found;
use super::hull_narrow::{domain, patch, rectangle};
use super::shape::{Domain, RawContact};
use super::surface::Feature;
use creeer_math::glam::DVec3;

/// Fewest flush faces of one body on one surface that are merged (fewer press as they are).
pub(super) const MIN_FACES: usize = 4;
/// How far apart (m) two faces' planes may lie and still be one plane. Coordinates reach a
/// planet radius, where an f64 has about a nanometre.
const COPLANAR: f64 = 1.0e-6;
/// How far apart (unit vectors) two normals may be and still be one direction.
const PARALLEL: f64 = 1.0e-9;
/// Least cosine between a face and the contact normal for it to be merged (about 26 degrees).
const FACING_MIN: f64 = 0.9;

/// A face found in a row of four contacts, its flat place in the world.
struct Face {
    /// Index of its first contact in the found list.
    start: usize,
    /// The contacts' normal, from B to A (unit): the other side's face turns it.
    normal: DVec3,
    /// The normal of the face the corners lie on, away from its body (unit).
    face_normal: DVec3,
    /// The corners' plane (face_normal·x), and the other side's plane along `normal`.
    offsets: (f64, f64),
    /// Whether its corners are on A.
    corner_on_a: bool,
    /// The polygon that presses, in the world.
    polygon: Vec<DVec3>,
}

/// The face whose four contacts start at `found[i]`, if it is one that may be merged.
fn face_at(found: &[Found], i: usize) -> Option<Face> {
    let (a, na, b, raw) = &found[i];
    let first = raw.patch.as_ref()?;
    if first.index != 0 || first.facing.is_some() || !flat(raw) {
        return None;
    }
    let row = found.get(i..i + 4)?;
    for (k, (ra, rna, rb, r)) in row.iter().enumerate() {
        let v = r.patch.as_ref()?;
        let same = (ra, rna, rb) == (a, na, b)
            && usize::from(v.index) == k
            && v.corner_on_a == first.corner_on_a
            && v.domain == first.domain
            && r.follows == raw.follows
            && flat(r)
            && (r.normal - raw.normal).length() < PARALLEL;
        if !same {
            return None;
        }
    }
    type Point = fn(&RawContact) -> DVec3;
    let (on_body, on_other): (Point, Point) = if first.corner_on_a {
        (|r| r.point_a, |r| r.point_b)
    } else {
        (|r| r.point_b, |r| r.point_a)
    };
    let corners: [DVec3; 4] = std::array::from_fn(|k| on_body(&row[k].3));
    let (u, v) = (corners[1] - corners[0], corners[3] - corners[0]);
    // The face the corners lie on: turned from the body, towards the other side.
    let away = if first.corner_on_a {
        -raw.normal
    } else {
        raw.normal
    };
    let mut face_normal = u.cross(v).normalize_or_zero();
    if face_normal.dot(away) < 0.0 {
        face_normal = -face_normal;
    }
    if face_normal.dot(away) < FACING_MIN {
        return None;
    }
    // The other side is the plane the corners were projected on: one depth along `normal`.
    let (lo, hi) = row
        .iter()
        .map(|r| raw.normal.dot(on_other(&r.3)))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    if hi - lo >= COPLANAR {
        return None;
    }
    let polygon = first
        .domain
        .points()
        .iter()
        .map(|&[s, t]| corners[0] + u * s + v * t)
        .collect();
    Some(Face {
        start: i,
        normal: raw.normal,
        face_normal,
        offsets: (face_normal.dot(corners[0]), lo),
        corner_on_a: first.corner_on_a,
        polygon,
    })
}

/// Whether a contact is one of a flat face pressing on a flat surface.
fn flat(raw: &RawContact) -> bool {
    raw.bend.is_none()
        && raw.inset == 0.0
        && raw.radius_a == 0.0
        && raw.radius_b == 0.0
        && raw.features == [Feature::Face, Feature::Face]
        && raw
            .patch
            .as_ref()
            .is_some_and(|p| !matches!(p.domain, Domain::Sampled(_)))
}

/// Whether two faces are flush: of one pair of bodies, in one plane, pressing on one plane.
fn flush(a: &Face, b: &Face, found: &[Found]) -> bool {
    let (fa, fb) = (&found[a.start], &found[b.start]);
    (fa.0, fa.1, fa.2) == (fb.0, fb.1, fb.2)
        && fa.3.follows == fb.3.follows
        && a.corner_on_a == b.corner_on_a
        && (a.normal - b.normal).length() < PARALLEL
        && (a.face_normal - b.face_normal).length() < PARALLEL
        && (a.offsets.0 - b.offsets.0).abs() < COPLANAR
        && (a.offsets.1 - b.offsets.1).abs() < COPLANAR
}

/// The convex hull of `points` (in the plane normal to `up`), counter-clockwise seen from
/// along `up` (Andrew's monotone chain); none when they do not span an area.
fn convex_hull(points: &[DVec3], up: DVec3) -> Option<Vec<DVec3>> {
    let e1 = up.any_orthonormal_vector();
    let e2 = up.cross(e1);
    let mut p: Vec<(f64, f64, DVec3)> = points.iter().map(|&q| (q.dot(e1), q.dot(e2), q)).collect();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0e-9 && (a.1 - b.1).abs() < 1.0e-9);
    if p.len() < 3 {
        return None;
    }
    let cross = |o: &(f64, f64, DVec3), a: &(f64, f64, DVec3), b: &(f64, f64, DVec3)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut hull: Vec<(f64, f64, DVec3)> = Vec::with_capacity(2 * p.len());
    for q in &p {
        while hull.len() >= 2 && cross(&hull[hull.len() - 2], &hull[hull.len() - 1], q) <= 1.0e-12 {
            hull.pop();
        }
        hull.push(*q);
    }
    let lower = hull.len() + 1;
    for q in p.iter().rev().skip(1) {
        while hull.len() >= lower
            && cross(&hull[hull.len() - 2], &hull[hull.len() - 1], q) <= 1.0e-12
        {
            hull.pop();
        }
        hull.push(*q);
    }
    hull.pop();
    (hull.len() >= 3).then(|| hull.into_iter().map(|h| h.2).collect())
}

/// The one patch of a cluster of flush faces (their contacts), or none when they cannot be
/// merged (their polygons span no area).
fn merged(found: &[Found], cluster: &[Face]) -> Option<Vec<RawContact>> {
    let first = &cluster[0];
    let points: Vec<DVec3> = cluster
        .iter()
        .flat_map(|f| f.polygon.iter().copied())
        .collect();
    let face_normal = first.face_normal;
    let ring = convex_hull(&points, face_normal)?;
    let rect = rectangle(&ring, face_normal);
    let dom = domain(&rect, &ring);
    // The other contact of each corner is its projection on the other side's plane.
    let fixed_plane = first.offsets.1;
    let normal = first.normal;
    let follows = found[first.start].3.follows;
    Some(patch(
        &rect,
        &dom,
        (normal, follows),
        first.corner_on_a,
        |p| p - normal * (normal.dot(p) - fixed_plane),
    ))
}

/// `found` with every cluster of at least [`MIN_FACES`] flush faces of one body on one fixed
/// surface replaced by the one patch of their support polygon, at the place of the first.
pub(super) fn merge_flush_faces(found: Vec<Found>) -> Vec<Found> {
    let mut faces: Vec<Face> = Vec::new();
    let mut i = 0;
    while i < found.len() {
        match face_at(&found, i) {
            Some(face) => {
                faces.push(face);
                i += 4;
            }
            None => i += 1,
        }
    }
    if faces.len() < MIN_FACES {
        return found;
    }
    let mut clusters: Vec<Vec<Face>> = Vec::new();
    for face in faces {
        match clusters.iter_mut().find(|c| flush(&c[0], &face, &found)) {
            Some(c) => c.push(face),
            None => clusters.push(vec![face]),
        }
    }
    // First contact of each cluster to its merged contacts; every other member's rows go.
    let mut replace: std::collections::BTreeMap<usize, Vec<RawContact>> = Default::default();
    let mut drop = vec![false; found.len()];
    for cluster in clusters.iter().filter(|c| c.len() >= MIN_FACES) {
        let Some(raws) = merged(&found, cluster) else {
            continue;
        };
        for f in cluster {
            drop[f.start..f.start + 4].fill(true);
        }
        replace.insert(cluster[0].start, raws);
    }
    if replace.is_empty() {
        return found;
    }
    let mut out = Vec::with_capacity(found.len());
    for (i, item) in found.into_iter().enumerate() {
        if let Some(raws) = replace.remove(&i) {
            let (a, na, b, _) = (item.0, item.1, item.2, ());
            out.extend(raws.into_iter().map(|raw| (a, na, b, raw)));
        } else if !drop[i] {
            out.push(item);
        }
    }
    out
}
