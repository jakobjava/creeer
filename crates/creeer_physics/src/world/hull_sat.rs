//! Hull against hull (and against box, as a hull): the separating-axis test of convex
//! polyhedra (D. Gregorius, "The Separating Axis Test between Convex Polyhedra", GDC 2013),
//! with face clipping as for boxes (`sat.rs`).
//!
//! The candidates are each hull's face normals and the cross products of edge pairs whose
//! arcs on the Gauss map cross (only those pairs can touch edge to edge). The axis of least
//! penetration decides the contact: across a face, the other hull's face that presses on it
//! (`pressing`) is clipped against the reference face's sides, a patch (`hull_narrow.rs`);
//! across an edge pair lying across a face, that face's patch (`edge_on_face`); across
//! crossed edges, the closest points of the two edges are a point contact of crossed
//! (rounded) edges.

use super::contact::law::FACING;
use super::hull::Hull;
use super::hull_narrow::{Placed, domain_into, patch};
use super::sat::{ACROSS, BIAS, closest_points};
use super::scratch::{EdgeBits, Scratch};
use super::shape::{Domain, Follows, Pose, RawContact};
use super::surface::Feature;
use creeer_math::glam::DVec3;
mod sweep;
pub(super) use sweep::{Sweep, surf_caches, with_sweep, with_sweep_cached, with_sweep_inner};

/// Contacts between hull A and hull B whose gap is below `margin`.
/// Test entry (the pair loop goes through the inner path with scratch passed down).
#[allow(dead_code)]
pub fn hull_hull(pose_a: Pose, a: &Hull, pose_b: Pose, b: &Hull, margin: f64) -> Vec<RawContact> {
    crate::world::scratch::with(|s| hull_hull_inner(pose_a, a, pose_b, b, margin, s))
}

pub(in crate::world) fn hull_hull_inner(
    pose_a: Pose,
    a: &Hull,
    pose_b: Pose,
    b: &Hull,
    margin: f64,
    s: &mut crate::world::scratch::Scratch,
) -> Vec<RawContact> {
    with_sweep_inner((pose_a, a), (pose_b, b), margin, None, s)
}

fn contacts(a: &Placed<'_>, b: &Placed<'_>, margin: f64, sweep: Option<&Sweep>, s: &mut Scratch) -> Vec<RawContact> {
    let (separation_a, face_a) = face_query(a, b, margin);
    if separation_a > margin {
        return Vec::new();
    }
    let (separation_b, face_b) = face_query(b, a, margin);
    if separation_b > margin {
        return Vec::new();
    }
    if let Some(s) = sweep {
        let axis = if separation_a >= separation_b {
            a.normals[face_a]
        } else {
            -b.normals[face_b]
        };
        if s.apart(a, b, axis, separation_a.max(separation_b)) {
            return Vec::new();
        }
    }
    let edges = edge_query(a, b, s);
    if edges.is_some_and(|(separation, ..)| separation > margin) {
        return Vec::new();
    }
    let face = separation_a.max(separation_b);
    // An edge lying across a face, wherever the edges are within the bias of the faces: the
    // face's patch whichever axis the test would take, so the contact does not change with it.
    if let Some((separation, i, j, axis)) = edges
        && separation > face - BIAS
        && let Some(patch) = edge_on_face(a, (i, j), b, (separation, axis), margin, s)
    {
        return patch;
    }
    // Edge axes only when clearly better than the faces (as for boxes: no flicker at rest).
    if let Some((separation, i, j, axis)) = edges
        && separation > face + BIAS
    {
        let ends = |p: &Placed<'_>, e: usize| {
            let [u, v] = p.edges()[e].ends;
            (p.vertices[u], p.vertices[v])
        };
        let ((pa, qa), (pb, qb)) = (ends(a, i), ends(b, j));
        let (point_a, point_b) = closest_points(pa, qa, pb, qb);
        // The axis points out of A, the normal from B to A.
        return vec![RawContact {
            point_a,
            point_b,
            normal: -axis,
            radius_a: 0.0,
            radius_b: 0.0,
            features: [Feature::Edge, Feature::Edge],
            patch: None,
            bend: None,
            follows: Follows::Edges((qa - pa).normalize(), (qb - pb).normalize()),
            inset: 0.0,
        }];
    }
    let pressing = if separation_a >= separation_b {
        pressing(a, face_a, b, &[], margin, s).map(|p| (p, true))
    } else {
        pressing(b, face_b, a, &[], margin, s).map(|p| (p, false))
    };
    pressing.map_or_else(Vec::new, |(p, reference_is_a)| {
        let (reference, incident) = if reference_is_a { (a, b) } else { (b, a) };
        clip_flat(reference, incident, &p, reference_is_a, margin, s)
    })
}

/// An edge pair taken as the axis (`i` of A, `j` of B, `separation` along it), seen as the
/// face beside one of the edges that the other edge lies across: that face's patch, if it
/// is pressed (where it presses: its own polygon's deepest point) within the bias of the
/// edges.
///
/// A long hull's face axis is set by the other hull's vertices metres away, beyond the
/// face, below its plane (a felled log lying across another: the face's separation swung
/// by a millimetre for a turn of 0.3 mrad), so the edges win the test. But an edge lying
/// across a face touches it along a line, from where it crosses one of the face's edges to
/// where it crosses the next. The edge pair names only the deeper end: as the log rocked,
/// the other end became the deeper one, found 66 µm in where the last held 27 µm, and the
/// log never slept (ADR-0024, "G2.0: rest"). The face's patch holds the whole line.
fn edge_on_face(
    a: &Placed<'_>,
    (i, j): (usize, usize),
    b: &Placed<'_>,
    (separation, axis): (f64, DVec3),
    margin: f64,
    s: &mut Scratch,
) -> Option<Vec<RawContact>> {
    let beside = |p: &Placed<'_>, e: usize| p.edges()[e].faces;
    let mut best: Option<(f64, Pressing, bool)> = None;
    for (reference, edge, incident, other, is_a) in [(a, i, b, j, true), (b, j, a, i, false)] {
        // The face beside one edge, pressed by a face beside the edge lying across it.
        for f in beside(reference, edge) {
            let Some(p) = pressing(reference, f, incident, &beside(incident, other), margin, s) else {
                continue;
            };
            // As deep as the edges, and of those the face the other edge lies flattest
            // across: its normal nearest the edges' axis (either face beside an edge is as
            // deep where the edges cross, and taking the nearer in depth flipped a trunk's
            // patch from one face to the other and back, G2.0).
            let aligned = reference.normals[f].dot(axis).abs();
            if (p.separation - separation).abs() <= BIAS
                && aligned >= ACROSS
                && best.as_ref().is_none_or(|(x, ..)| aligned > *x)
            {
                best = Some((aligned, p, is_a));
            }
        }
    }
    let (_, p, reference_is_a) = best?;
    let (reference, incident) = if reference_is_a { (a, b) } else { (b, a) };
    Some(clip_flat(reference, incident, &p, reference_is_a, margin, s))
}

/// The patch of `pressing` and of the reference hull's other faces in its plane (within
/// `ACROSS`) that the same incident face presses: one flat region of the hull, each face's
/// part of it its own patch.
///
/// A felled trunk's faces along its length lie in nearly one plane, bent a little at each
/// ring. An edge of a player's body box lying across such a trunk where two of its rings meet
/// presses on both faces; the edge pair named one end of the line or the other as the trunk
/// rocked, and with it one face (16, then 17: 362 µm in at one, 388 µm found at the other).
/// The face's patch held its part of the line alone: each time the choice changed the other
/// part was found pressed in, 0.34 J beyond what the last step left, every ten ticks for good
/// (ADR-0024, "G2.0: at rest"). Each face clips the incident face to its own sides, so the
/// patches cover disjoint parts of the overlap.
fn clip_flat(
    reference: &Placed<'_>,
    incident: &Placed<'_>,
    pressing_face: &Pressing,
    reference_is_a: bool,
    margin: f64,
    s: &mut Scratch,
) -> Vec<RawContact> {
    let mut contacts = clip(reference, incident, pressing_face, reference_is_a, s);
    let normal = reference.normals[pressing_face.face];
    for (g, n) in reference.normals.iter().enumerate() {
        if g == pressing_face.face || n.dot(normal) < ACROSS {
            continue;
        }
        if let Some(p) = pressing(reference, g, incident, &[pressing_face.incident], margin, s) {
            contacts.extend(clip(reference, incident, &p, reference_is_a, s));
        }
    }
    contacts
}

/// The largest separation of `other` from a face plane of `reference`, and that face.
fn face_query(reference: &Placed<'_>, other: &Placed<'_>, margin: f64) -> (f64, usize) {
    let mut best = (f64::NEG_INFINITY, 0);
    for (f, (&n, &d)) in reference.normals.iter().zip(&reference.offsets).enumerate() {
        let deepest = other
            .vertices
            .iter()
            .map(|v| n.dot(*v))
            .fold(f64::INFINITY, f64::min);
        if deepest - d > best.0 {
            best = (deepest - d, f);
        }
        // One face alone separating them past the margin ends the pair: no contact either
        // way, and the faces after it need not be tested (the scan otherwise always paid
        // every face of both hulls before the edge test).
        if best.0 > margin {
            break;
        }
    }
    best
}

/// The largest separation along the cross product of an edge of `a` and an edge of `b` that
/// can touch (their arcs on the Gauss map cross): (separation, edge of a, edge of b, axis
/// pointing out of a).
fn edge_query(a: &Placed<'_>, b: &Placed<'_>, s: &mut Scratch) -> Option<(f64, usize, usize, DVec3)> {
    let centre = a.inside();
    // Each edge's own quantities, taken once: the outer loop used to rebuild the
    // inner edge's direction and both Gauss-map crosses for every pair, so a
    // many-faced pair paid edges² crosses where edges suffice. The values are
    // the same ones, computed the same way; only the repetition is gone.
    let bits = |p: &Placed<'_>, mirror: bool, out: &mut Vec<EdgeBits>| {
        out.clear();
        out.reserve(p.edges().len());
        for e in p.edges().iter() {
            let (pa, qa) = (p.vertices[e.ends[0]], p.vertices[e.ends[1]]);
            let (f1, f2) = (p.normals[e.faces[0]], p.normals[e.faces[1]]);
            // B's Gauss map is mirrored: the Minkowski difference A − B.
            let (n1, n2) = if mirror { (-f1, -f2) } else { (f1, f2) };
            let d = qa - pa;
            out.push((pa, d, n1, n2, n2.cross(n1), d.length()));
        }
    };
    bits(a, false, &mut s.edges[0]);
    bits(b, true, &mut s.edges[1]);
    let mut best: Option<(f64, usize, usize, DVec3)> = None;
    for (i, &(pa, da, u1, u2, a_cross, len_a)) in s.edges[0].iter().enumerate() {
        for (j, &(pb, db, w1, w2, dxc, len_b)) in s.edges[1].iter().enumerate() {
            // The Gauss-map arcs cross (the Minkowski-face test), each sign
            // tested as soon as its products are known; a failed sign is the
            // same refusal the combined test gave.
            let (cba, dba) = (w1.dot(a_cross), w2.dot(a_cross));
            let p = cba * dba;
            if p >= 0.0 || p.is_nan() {
                continue;
            }
            let (adc, bdc) = (u1.dot(dxc), u2.dot(dxc));
            let (p, q) = (adc * bdc, cba * bdc);
            if p >= 0.0 || p.is_nan() || q <= 0.0 || q.is_nan() {
                continue;
            }
            let cross = da.cross(db);
            let length = cross.length();
            // Parallel edges: their faces' axes cover them.
            if length < 1e-6 * (len_a * len_b) {
                continue;
            }
            let mut axis = cross / length;
            if axis.dot(pa - centre) < 0.0 {
                axis = -axis;
            }
            let separation = axis.dot(pb - pa);
            if best.is_none_or(|(s, ..)| separation > s) {
                best = Some((separation, i, j, axis));
            }
        }
    }
    best
}

/// A face of the reference hull, the incident hull's face that presses on it, and the part
/// of that face over it.
#[derive(Clone)]
pub(super) struct Pressing {
    /// The reference face.
    face: usize,
    /// The incident face.
    incident: usize,
    /// The incident face clipped against the reference face's sides.
    polygon: Vec<DVec3>,
    /// The polygon's least height above the reference face's plane (m).
    separation: f64,
}

/// The face of `incident` that presses on face `f` of `reference`: of the faces `among`
/// (none: all), clipped against the face's sides and within `margin` of it, the most
/// opposed to it of those that reach within the bias of the deepest.
///
/// For boxes the most opposed of all faces is the one (`sat.rs`). A long hull has many
/// nearly parallel faces along its length, and the most opposed may lie metres from the
/// face: a log lying across another found it clipped away, and no contact, and went 1 mm
/// into the other in the next step (G2.0). Taken as the most opposed that reaches over the
/// face at all, it was a face of the next ring 66 µm short of where the edges crossed, and
/// the patch changed from step to step with the edges' (an edge lying across a face is
/// pressed in by either face beside it, `edge_on_face`). The deepest decides as the edges
/// do; of the faces beside the edge, both as deep, the most opposed.
fn pressing(
    reference: &Placed<'_>,
    f: usize,
    incident: &Placed<'_>,
    among: &[usize],
    margin: f64,
    s: &mut Scratch,
) -> Option<Pressing> {
    let (normal, offset) = (reference.normals[f], reference.offsets[f]);
    let depth = |p: DVec3| normal.dot(p) - offset;
    let facing = |g: usize| incident.normals[g].dot(normal);
    let order = &mut s.order;
    order.clear();
    if among.is_empty() {
        order.extend(0..incident.normals.len());
    } else {
        order.extend(among.iter().copied());
    }
    order.sort_by(|&x, &y| facing(x).total_cmp(&facing(y)));
    reference.ring_into(f, &mut s.ring);
    let ring = &s.ring[..];
    let found = &mut s.found;
    found.clear();
    for (k, &opposed) in order.iter().enumerate() {
        let first = k == 0 && among.is_empty();
        if !first && facing(opposed) >= -FACING {
            break;
        }
        incident.ring_into(opposed, &mut s.poly0);
        let mut src_is_poly0 = true;
        for k in 0..ring.len() {
            let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
            // The side plane through edge p–q, normal out of the face (rings run
            // counter-clockwise seen from outside).
            let side = (q - p).cross(normal).normalize();
            let dist = |v: DVec3| side.dot(v - p);
            if src_is_poly0 {
                clip_by_into(&s.poly0[..], dist, &mut s.poly1);
            } else {
                clip_by_into(&s.poly1[..], dist, &mut s.poly0);
            }
            src_is_poly0 = !src_is_poly0;
        }
        let polygon = if src_is_poly0 { &mut s.poly0 } else { &mut s.poly1 };
        polygon.dedup_by(|x, y| (*x - *y).length() < 1e-9);
        if polygon.len() > 1 && (polygon[0] - polygon[polygon.len() - 1]).length() < 1e-9 {
            polygon.pop();
        }
        let separation = polygon
            .iter()
            .map(|&p| depth(p))
            .fold(f64::INFINITY, f64::min);
        if polygon.len() >= 3 && separation < margin {
            found.push(Pressing {
                face: f,
                incident: opposed,
                polygon: polygon.clone(),
                separation,
            });
        }
    }
    let deepest = found
        .iter()
        .map(|p| p.separation)
        .fold(f64::INFINITY, f64::min);
    found
        .iter()
        .find(|p| p.separation <= deepest + BIAS)
        .cloned()
}

/// The patch of `pressing`: its corners on the incident hull. `reference_is_a` says which
/// is hull A.
fn clip(
    reference: &Placed<'_>,
    incident: &Placed<'_>,
    pressing: &Pressing,
    reference_is_a: bool,
    s: &mut Scratch,
) -> Vec<RawContact> {
    let f = pressing.face;
    let (normal, offset) = (reference.normals[f], reference.offsets[f]);
    let depth = |p: DVec3| normal.dot(p) - offset;
    let rectangle = incident.rectangle(pressing.incident);
    domain_into(&rectangle, &pressing.polygon, &mut s.points);
    let domain = Domain::part(&s.points[..]);
    // The normal from B to A.
    let along = if reference_is_a { -normal } else { normal };
    let follows = if reference_is_a {
        Follows::A
    } else {
        Follows::B
    };
    patch(
        &rectangle,
        &domain,
        (along, follows),
        !reference_is_a,
        |p| p - normal * depth(p),
    )
}

/// `polygon` without the part where `distance` is positive.
fn clip_by_into(polygon: &[DVec3], distance: impl Fn(DVec3) -> f64, clipped: &mut Vec<DVec3>) {
    clipped.clear();
    clipped.reserve(polygon.len() + 1);
    for m in 0..polygon.len() {
        let (u, w) = (polygon[m], polygon[(m + 1) % polygon.len()]);
        let (du, dw) = (distance(u), distance(w));
        if du <= 0.0 {
            clipped.push(u);
        }
        if (du < 0.0) != (dw < 0.0) {
            clipped.push(u + (w - u) * (du / (du - dw)));
        }
    }
}
