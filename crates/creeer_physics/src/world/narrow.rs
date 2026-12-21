//! Contact detection between pairs of shapes (gap below `margin`).
//!
//! Every contact says what touches on each side (face, edge, corner, ball: its curvature
//! sets the Hertz law, `contact/law.rs`). A box's face pressed against a flat is a patch:
//! all corners of the face, so the pressure can be integrated over it.

use super::contact::law::FACING;
use super::hull::Hull;
use super::hull_narrow::{hull_plane_inner, sphere_hull_inner};
use super::hull_sat::hull_hull_inner;
use super::sat::box_box_inner;
use super::shape::{Domain, Follows, PatchVertex, Pose, RawContact, Shape, StaticShape};
use super::surface::Feature;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// Contacts of shape `a` with shape `b` (normal from b to a).
pub fn shapes(a: (Pose, &Shape), b: (Pose, &Shape), margin: f64) -> Vec<RawContact> {
    crate::world::scratch::with(|s| shapes_inner(a, b, margin, s))
}

pub(super) fn shapes_inner(
    a: (Pose, &Shape),
    b: (Pose, &Shape),
    margin: f64,
    s: &mut crate::world::scratch::Scratch,
) -> Vec<RawContact> {
    match (a.1, b.1) {
        (Shape::Sphere { radius: ra }, Shape::Sphere { radius: rb }) => {
            let diff = a.0.position - b.0.position;
            let distance = diff.length();
            let normal = if distance > 1e-12 {
                diff / distance
            } else {
                DVec3::Y
            };
            keep(
                RawContact {
                    point_a: a.0.position,
                    point_b: b.0.position,
                    normal,
                    radius_a: *ra,
                    radius_b: *rb,
                    features: [Feature::Round(*ra), Feature::Round(*rb)],
                    patch: None,
                    bend: None,
                    follows: Follows::Neither,
                    inset: 0.0,
                },
                margin,
            )
        }
        (Shape::Sphere { radius }, Shape::Box { half }) => {
            sphere_box(a.0.position, *radius, b.0, *half, margin)
        }
        (Shape::Box { half }, Shape::Sphere { radius }) => {
            sphere_box(b.0.position, *radius, a.0, *half, margin)
                .into_iter()
                .map(flip)
                .collect()
        }
        (Shape::Box { half: ha }, Shape::Box { half: hb }) => box_box_inner(a.0, *ha, b.0, *hb, margin, s),
        (Shape::Sphere { radius }, Shape::Hull(hull)) => {
            sphere_hull_inner(a.0.position, *radius, b.0, hull, margin, s)
        }
        (Shape::Hull(hull), Shape::Sphere { radius }) => {
            sphere_hull_inner(b.0.position, *radius, a.0, hull, margin, s)
                .into_iter()
                .map(flip)
                .collect()
        }
        (Shape::Hull(ha), Shape::Hull(hb)) => hull_hull_inner(a.0, ha, b.0, hb, margin, s),
        // A box against a hull is a hull against a hull.
        (Shape::Hull(hull), Shape::Box { half }) => {
            let cuboid = Hull::cuboid_arc(*half);
            hull_hull_inner(a.0, hull, b.0, &cuboid, margin, s)
        }
        (Shape::Box { half }, Shape::Hull(hull)) => {
            let cuboid = Hull::cuboid_arc(*half);
            hull_hull_inner(a.0, &cuboid, b.0, hull, margin, s)
        }
    }
}

/// Contacts of shape `a` with fixed geometry.
pub fn with_static(a: (Pose, &Shape), b: &StaticShape, margin: f64) -> Vec<RawContact> {
    crate::world::scratch::with(|s| with_static_inner(a, b, margin, s))
}

pub(super) fn with_static_inner(
    a: (Pose, &Shape),
    b: &StaticShape,
    margin: f64,
    s: &mut crate::world::scratch::Scratch,
) -> Vec<RawContact> {
    match (b, a.1) {
        (StaticShape::Plane { normal, offset }, Shape::Sphere { radius }) => {
            let c = a.0.position;
            keep(
                RawContact {
                    point_a: c,
                    point_b: c - *normal * (normal.dot(c) - *offset),
                    normal: *normal,
                    radius_a: *radius,
                    radius_b: 0.0,
                    features: [Feature::Round(*radius), Feature::Face],
                    patch: None,
                    bend: None,
                    follows: Follows::Neither,
                    inset: 0.0,
                },
                margin,
            )
        }
        (StaticShape::Plane { normal, offset }, Shape::Box { half }) => {
            box_plane_inner(a.0, *half, *normal, *offset, margin)
        }
        (StaticShape::Plane { normal, offset }, Shape::Hull(hull)) => {
            hull_plane_inner(a.0, hull, *normal, *offset, margin, s)
        }
        (
            StaticShape::Box {
                center,
                rotation,
                half,
            },
            _,
        ) => shapes_inner(
            a,
            (pose(*center, *rotation), &Shape::Box { half: *half }),
            margin,
            s,
        ),
        (
            StaticShape::Cylinder {
                center,
                rotation,
                radius,
                length,
            },
            _,
        ) => cylinder_static_inner(a, *center, *rotation, *radius, *length, margin, s),
    }
}

/// Contacts of shape `a` with a fixed cylinder (axis `rotation`'s Z): the closest pair of
/// points between them, by alternating projection onto the two convex shapes (von Neumann:
/// each projection is exact — the cylinder's by clamping axial and radial coordinates, the
/// shape's by its own closest point — and the pair converges to the closest points). One
/// point: where the shapes meet at a point or cross at an angle, which is how a pole leans
/// on a trunk.
fn cylinder_static(
    a: (Pose, &Shape),
    center: DVec3,
    rotation: DQuat,
    radius: f64,
    length: f64,
    margin: f64,
) -> Vec<RawContact> {
    crate::world::scratch::with(|s| cylinder_static_inner(a, center, rotation, radius, length, margin, s))
}

fn cylinder_static_inner(
    a: (Pose, &Shape),
    center: DVec3,
    rotation: DQuat,
    radius: f64,
    length: f64,
    margin: f64,
    s: &mut crate::world::scratch::Scratch,
) -> Vec<RawContact> {
    let axis = rotation * DVec3::Z;
    let half = 0.5 * length;
    let on_cylinder = |p: DVec3| -> DVec3 {
        let rel = p - center;
        let axial = rel.dot(axis).clamp(-half, half);
        let radial = rel - axis * rel.dot(axis);
        let len = radial.length();
        let clamped = if len > radius && len > 1e-12 {
            radial * (radius / len)
        } else {
            radial
        };
        center + axis * axial + clamped
    };
    let mut on_shape = |p: DVec3| -> (DVec3, Feature) {
        match a.1 {
            Shape::Sphere { radius } => {
                let d = p - a.0.position;
                let dir = if d.length_squared() > 1e-24 {
                    d.normalize()
                } else {
                    a.0.rotation * DVec3::X
                };
                (a.0.position + dir * *radius, Feature::Round(*radius))
            }
            Shape::Box { half } => {
                let (point, _, feature) = closest_on_box(p, a.0, *half);
                (point, feature)
            }
            Shape::Hull(hull) => {
                let (point, _, feature) = super::hull_narrow::closest_on_hull_inner(p, a.0, hull, s);
                (point, feature)
            }
        }
    };
    let mut pb = on_cylinder(a.0.position);
    let (mut pa, mut feature) = on_shape(pb);
    for _ in 0..64 {
        let next_b = on_cylinder(pa);
        let (next_a, next_feature) = on_shape(next_b);
        let moved = (next_a - pa).length_squared() + (next_b - pb).length_squared();
        (pa, pb, feature) = (next_a, next_b, next_feature);
        if moved < 1e-20 {
            break;
        }
    }
    // The normal is the cylinder's radial at the contact point (on its side): at a touching
    // pair the points coincide and their difference is convergence noise, tilted any way —
    // a pole's whole-side contact read 35° off its true normal that way. On a cap rim the
    // pair direction stands.
    let diff = pa - pb;
    let axial = (pb - center).dot(axis);
    let radial = (pb - center).reject_from(axis);
    let normal = if radial.length_squared() > 1e-24 && axial.abs() < half - 1e-9 {
        radial.normalize()
    } else if diff.length_squared() > 1e-24 {
        diff.normalize()
    } else {
        radial.normalize_or(rotation * DVec3::X)
    };
    // Side contacts carry the round sides' centre points and radii, as sphere contacts do
    // (`RawContact::gap` subtracts the radii from the centre distance): B's point is the
    // cylinder axis at the contact's station and `radius_b` the cylinder's radius, so a
    // body spinning on a trunk feels Lubkin drilling friction about the contact normal
    // (with surface points and radius 0 it rolled around the trunk unchecked — the
    // tree-joints roll-off). On the side the decomposition is exact: the surface point is
    // the axis point grown by `radius` along the (radial) normal. Cap and rim contacts
    // keep surface points with radius 0 (there the normal is not the radial, and the
    // decomposition would misstate the gap). A's ball likewise carries its centre.
    let side = radial.length_squared() > 1e-24 && axial.abs() < half - 1e-9;
    let (point_a, radius_a, point_b, radius_b) = if side {
        let axis_pt = center + axis * axial;
        match a.1 {
            Shape::Sphere { radius: sphere_r } => (a.0.position, *sphere_r, axis_pt, radius),
            _ => (pa, 0.0, axis_pt, radius),
        }
    } else {
        (pa, 0.0, pb, 0.0)
    };
    keep(
        RawContact {
            point_a,
            point_b,
            normal,
            radius_a,
            radius_b,
            features: [feature, Feature::Round(radius)],
            patch: None,
            bend: None,
            follows: Follows::Neither,
            inset: 0.0,
        },
        margin,
    )
}

/// A box (A) against the solid below the plane n·x = offset: every face turned towards the
/// plane is a patch of its four corners, if any of them is within `margin`. Together the
/// faces turned down are the box's underside, each counted with its area seen along the
/// normal, so the pressure is integrated over the box's whole footprint.
pub fn box_plane(
    pose: Pose,
    half: DVec3,
    normal: DVec3,
    offset: f64,
    margin: f64,
) -> Vec<RawContact> {
    box_plane_inner(pose, half, normal, offset, margin)
}

fn box_plane_inner(
    pose: Pose,
    half: DVec3,
    normal: DVec3,
    offset: f64,
    margin: f64,
) -> Vec<RawContact> {
    let r = DMat3::from_quat(pose.rotation);
    let mut out = Vec::new();
    for k in 0..3 {
        for sign in [-1.0, 1.0] {
            let outward = r.col(k) * sign;
            if outward.dot(normal) >= -FACING {
                continue;
            }
            let corners = face(pose.position, r, half, k, sign);
            if corners.iter().all(|&v| normal.dot(v) - offset >= margin) {
                continue;
            }
            for (i, &v) in corners.iter().enumerate() {
                out.push(RawContact {
                    point_a: v,
                    point_b: v - normal * (normal.dot(v) - offset),
                    normal,
                    radius_a: 0.0,
                    radius_b: 0.0,
                    features: [Feature::Face, Feature::Face],
                    patch: Some(PatchVertex {
                        index: u8::try_from(i).expect("four"),
                        corner_on_a: true,
                        domain: Domain::WHOLE,
                        facing: None,
                    }),
                    bend: None,
                    follows: Follows::Neither,
                    inset: 0.0,
                });
            }
        }
    }
    out
}

/// The corners, in order around it, of a box's face across axis `k` on side `sign`.
pub(super) fn face(center: DVec3, r: DMat3, half: DVec3, k: usize, sign: f64) -> [DVec3; 4] {
    let middle = center + r.col(k) * (half[k] * sign);
    let (u, v) = (
        r.col((k + 1) % 3) * half[(k + 1) % 3],
        r.col((k + 2) % 3) * half[(k + 2) % 3],
    );
    [
        middle + u + v,
        middle - u + v,
        middle - u - v,
        middle + u - v,
    ]
}

fn keep(contact: RawContact, margin: f64) -> Vec<RawContact> {
    if contact.gap() < margin {
        vec![contact]
    } else {
        Vec::new()
    }
}

fn flip(c: RawContact) -> RawContact {
    RawContact {
        point_a: c.point_b,
        point_b: c.point_a,
        normal: -c.normal,
        radius_a: c.radius_b,
        radius_b: c.radius_a,
        features: [c.features[1], c.features[0]],
        patch: c.patch,
        bend: None,
        follows: match c.follows {
            Follows::A => Follows::B,
            Follows::B => Follows::A,
            Follows::Edges(a, b) => Follows::Edges(b, a),
            Follows::ShapeA => Follows::ShapeB,
            Follows::ShapeB => Follows::ShapeA,
            Follows::Neither => Follows::Neither,
        },
        inset: c.inset,
    }
}

/// Sphere (centre `c`) against a box: the closest point on the box, or, from inside, the
/// nearest face. The box touches with a face, an edge or a corner, as the closest point
/// lies on one, two or three of its face planes.
fn sphere_box(c: DVec3, radius: f64, pose: Pose, half: DVec3, margin: f64) -> Vec<RawContact> {
    let (point_b, normal, feature) = closest_on_box(c, pose, half);
    keep(
        RawContact {
            point_a: c,
            point_b,
            normal,
            radius_a: radius,
            radius_b: 0.0,
            features: [Feature::Round(radius), feature],
            patch: None,
            bend: None,
            follows: Follows::ShapeB,
            inset: 0.0,
        },
        margin,
    )
}

/// The point of a box closest to `c`, or from inside the nearest point of its nearest face;
/// the normal there towards `c` (out of the box); and the feature it lies on.
pub(super) fn closest_on_box(c: DVec3, pose: Pose, half: DVec3) -> (DVec3, DVec3, Feature) {
    let r = DMat3::from_quat(pose.rotation);
    let local = r.transpose() * (c - pose.position);
    let clamped = local.clamp(-half, half);
    let (point_b, normal, feature) = if local == clamped {
        // Centre inside: push out through the nearest face.
        let room = half - local.abs();
        let k = if room.x <= room.y && room.x <= room.z {
            0
        } else if room.y <= room.z {
            1
        } else {
            2
        };
        let mut face = local;
        face[k] = half[k] * local[k].signum();
        let mut n = DVec3::ZERO;
        n[k] = local[k].signum();
        (pose.position + r * face, r * n, Feature::Face)
    } else {
        let world = pose.position + r * clamped;
        let outside = (0..3).filter(|&k| local[k].abs() > half[k]).count();
        let feature = match outside {
            1 => Feature::Face,
            2 => Feature::Edge,
            _ => Feature::Corner,
        };
        (world, (c - world).normalize(), feature)
    };
    (point_b, normal, feature)
}

/// A pose from a position and rotation.
pub fn pose(position: DVec3, rotation: DQuat) -> Pose {
    Pose { position, rotation }
}
