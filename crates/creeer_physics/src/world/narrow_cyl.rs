//! A shape against a fixed cylinder: alternating projection onto the two convex shapes.

use crate::world::shape::{Follows, Pose, RawContact, Shape};
use crate::world::surface::Feature;
use creeer_math::glam::{DQuat, DVec3};

/// Contacts of shape `a` with a fixed cylinder (axis `rotation`'s Z): the closest pair of
/// points between them, by alternating projection onto the two convex shapes (von Neumann:
/// each projection is exact — the cylinder's by clamping axial and radial coordinates, the
/// shape's by its own closest point — and the pair converges to the closest points). One
/// point: where the shapes meet at a point or cross at an angle, which is how a pole leans
/// on a trunk.
pub(in crate::world) fn cylinder_static(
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
                let (point, _, feature) = crate::world::narrow::closest_on_box(p, a.0, *half);
                (point, feature)
            }
            Shape::Hull(hull) => {
                let (point, _, feature) =
                    crate::world::hull_narrow::closest_on_hull_inner(p, a.0, hull, s);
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
    crate::world::narrow::keep(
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
