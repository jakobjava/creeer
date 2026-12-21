//! The face pressed against another (`hull_sat`'s patch of a face): which incident face
//! presses, its clipped polygon on scratch buffers, and the patch's contacts.

use crate::world::contact::law::FACING;
use crate::world::hull_narrow::{Placed, domain_into, patch};
use crate::world::sat::BIAS;
use crate::world::scratch::Scratch;
use crate::world::shape::{Domain, Follows, RawContact};
use creeer_math::glam::DVec3;

/// A face of the reference hull, the incident hull's face that presses on it, and the part
/// of that face over it.
#[derive(Clone)]
pub(super) struct Pressing {
    /// The reference face.
    pub face: usize,
    /// The incident face.
    pub incident: usize,
    /// The incident face clipped against the reference face's sides.
    pub polygon: Vec<DVec3>,
    /// The polygon's least height above the reference face's plane (m).
    pub separation: f64,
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
pub(in crate::world) fn pressing(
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
        let polygon = if src_is_poly0 {
            &mut s.poly0
        } else {
            &mut s.poly1
        };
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
pub(in crate::world) fn clip(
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
pub(in crate::world) fn clip_by_into(
    polygon: &[DVec3],
    distance: impl Fn(DVec3) -> f64,
    clipped: &mut Vec<DVec3>,
) {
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
