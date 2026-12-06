//! Translucent preview drawing, crossing nail markers, and shape geometry helpers for
//! [`crate::builder::Builder`].

use crate::builder::Placement;
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3, Vec3};
use creeer_net::entity::{EntityId, Kind, Shape as NetShape};
use creeer_render::{Camera, DebugLines, MeshId, Preview, Scene};
use creeer_server::client::Connection;
use creeer_sim::reach;
use std::f64::consts::FRAC_PI_2;

/// Draws the translucent preview mesh, crisp wireframe edges, and 2-click span anchor/guide line.
pub fn draw_preview(
    p: &Placement,
    scene: &mut Scene,
    lines: &mut DebugLines,
    unit_box: MeshId,
    unit_cylinder: MeshId,
    unit_sphere: MeshId,
) {
    let short_span = p.span.is_some_and(|(_, _, dist, len)| dist > len + 0.03);
    let (color, line_color) = if !p.valid {
        ([0.92, 0.28, 0.22], [1.0, 0.35, 0.25, 0.95])
    } else if short_span {
        ([0.95, 0.68, 0.20], [1.0, 0.78, 0.28, 0.95])
    } else {
        ([0.45, 0.88, 0.62], [0.60, 1.0, 0.75, 0.95])
    };
    let frame = Frame64::new(p.centre, p.turn);
    match &p.shape {
        NetShape::Box(half) => {
            scene.add_preview(Preview {
                mesh: unit_box,
                frame,
                scale: (*half * 2.0).as_vec3(),
                color,
                alpha: 0.42,
            });
            draw_box_edges(lines, p.centre, p.turn, *half, line_color);
        }
        NetShape::Sphere(r) => {
            #[allow(clippy::cast_possible_truncation)]
            let diameter = (*r * 2.0) as f32;
            scene.add_preview(Preview {
                mesh: unit_sphere,
                frame,
                scale: Vec3::splat(diameter),
                color,
                alpha: 0.42,
            });
        }
        NetShape::Hull(corners) => {
            if let Some((radius, length)) = crate::part_view::rod_of(corners) {
                let rot = p.turn * DQuat::from_rotation_z(-FRAC_PI_2);
                #[allow(clippy::cast_possible_truncation)]
                let scale = Vec3::new((radius * 2.0) as f32, length as f32, (radius * 2.0) as f32);
                scene.add_preview(Preview {
                    mesh: unit_cylinder,
                    frame: Frame64::new(p.centre, rot),
                    scale,
                    color,
                    alpha: 0.42,
                });
                let half = DVec3::new(0.5 * length, radius, radius);
                draw_box_edges(lines, p.centre, p.turn, half, line_color);
            } else {
                let (lo, hi) = corners
                    .iter()
                    .fold((DVec3::MAX, DVec3::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                let half = (hi - lo) * 0.5;
                scene.add_preview(Preview {
                    mesh: unit_box,
                    frame,
                    scale: (half * 2.0).as_vec3(),
                    color,
                    alpha: 0.42,
                });
                draw_box_edges(lines, p.centre, p.turn, half, line_color);
            }
        }
    }
    if let Some((a, b, _, _)) = p.span {
        let gold = [1.0, 0.85, 0.25, 1.0];
        lines.cross(a, 0.08, gold);
        lines.cross(b, 0.05, line_color);
        lines.line(a, b, [1.0, 0.88, 0.35, 0.8]);
    }
}

/// Draws subtle gold crossing markers at valid timber contacts within reach (brighter near aim).
pub fn draw_crossings(lines: &mut DebugLines, camera: &Camera, connection: &Connection) {
    let Some(avatar) = connection.avatar() else {
        return;
    };
    let up = avatar.position.normalize();
    let eye = reach::eye(avatar.position, up);
    let own = connection.welcome.as_ref().map(|w| w.avatar);
    let bars = collect_bars(connection, own, eye, reach::REACH + 2.0);
    if bars.len() < 2 {
        return;
    }
    let aim_point = connection
        .aim(camera.position, camera.forward(), reach::REACH + 0.5)
        .map(|h| h.point);
    for (i, a) in bars.iter().enumerate() {
        for b in &bars[i + 1..] {
            if a.body == b.body
                && a.nodes.is_some_and(|(x, y)| {
                    b.nodes
                        .is_some_and(|(u, v)| x == u || x == v || y == u || y == v)
                })
            {
                continue;
            }
            let (pa, pb) = nearest_segment_points(a.ends, b.ends);
            let diff = pb - pa;
            if diff.length() - a.radius - b.radius > 0.04 {
                continue;
            }
            if let Some(way) = diff.try_normalize()
                && way.dot(a.axis).abs() > 0.5
                && way.dot(b.axis).abs() > 0.5
            {
                continue;
            }
            let mark = 0.5 * (pa + pb) + up * (a.radius.max(b.radius) + 0.01);
            if (mark - eye).length() > reach::REACH + 0.5 {
                continue;
            }
            let near_aim = aim_point.is_some_and(|p| (p - mark).length() < 0.25);
            let color = if near_aim {
                [1.0, 0.90, 0.25, 1.0]
            } else {
                [1.0, 0.78, 0.25, 0.65]
            };
            lines.cross(mark, if near_aim { 0.055 } else { 0.032 }, color);
        }
    }
}

struct DrawnBar {
    body: EntityId,
    nodes: Option<(u32, u32)>,
    ends: (DVec3, DVec3),
    axis: DVec3,
    radius: f64,
}

fn collect_bars(
    connection: &Connection,
    own: Option<EntityId>,
    eye: DVec3,
    limit: f64,
) -> Vec<DrawnBar> {
    let mut out = Vec::new();
    for (id, pose) in connection.poses() {
        if Some(id) == own || (pose.position - eye).length() > limit + 3.0 {
            continue;
        }
        match connection.kinds.get(&id) {
            Some(Kind::Body(shape, _)) => {
                let corners = shape_corners(shape);
                let (long, len) = long_axis_and_len(&corners);
                if len < 0.25 {
                    continue;
                }
                let axis = (pose.orientation * long).normalize();
                let r = cross_radius(&corners, long);
                out.push(DrawnBar {
                    body: id,
                    nodes: None,
                    ends: (
                        pose.position - axis * (0.5 * len),
                        pose.position + axis * (0.5 * len),
                    ),
                    axis,
                    radius: r,
                });
            }
            Some(Kind::Structure(frame)) => {
                for (&[na, nb], &r) in frame.members.iter().zip(&frame.radii) {
                    if r <= 0.0 {
                        continue;
                    }
                    let (Some(a), Some(b)) =
                        (frame.nodes.get(na as usize), frame.nodes.get(nb as usize))
                    else {
                        continue;
                    };
                    let wa = pose.position + pose.orientation * *a;
                    let wb = pose.position + pose.orientation * *b;
                    let Some(axis) = (wb - wa).try_normalize() else {
                        continue;
                    };
                    out.push(DrawnBar {
                        body: id,
                        nodes: Some((na, nb)),
                        ends: (wa, wb),
                        axis,
                        radius: r,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn shape_corners(shape: &NetShape) -> Vec<DVec3> {
    match shape {
        NetShape::Box(h) => (0..8)
            .map(|k| {
                let s = |b: usize| if k & b == 0 { -1.0 } else { 1.0 };
                DVec3::new(s(1) * h.x, s(2) * h.y, s(4) * h.z)
            })
            .collect(),
        NetShape::Sphere(r) => DVec3::AXES
            .iter()
            .flat_map(|a| [*a * *r, -*a * *r])
            .collect(),
        NetShape::Hull(c) => c.clone(),
    }
}

pub(crate) fn long_axis_and_len(corners: &[DVec3]) -> (DVec3, f64) {
    let mut best = (DVec3::X, 0.0_f64);
    for a in [DVec3::X, DVec3::Y, DVec3::Z] {
        let (lo, hi) = corners.iter().fold((f64::MAX, f64::MIN), |(l, h), c| {
            (l.min(c.dot(a)), h.max(c.dot(a)))
        });
        let span = (hi - lo).max(0.0);
        if span > best.1 {
            best = (a, span);
        }
    }
    best
}

pub(crate) fn cross_radius(corners: &[DVec3], long: DVec3) -> f64 {
    corners
        .iter()
        .map(|c| c.reject_from(long).length())
        .fold(0.0, f64::max)
}

pub(crate) fn cross_axis(long: DVec3) -> DVec3 {
    if long == DVec3::X { DVec3::Y } else { DVec3::X }
}

pub(crate) fn orient_along(
    local_long: DVec3,
    world_dir: DVec3,
    ref_up: DVec3,
    roll_quarter: bool,
) -> DQuat {
    let dir = world_dir.normalize();
    let side = ref_up
        .cross(dir)
        .try_normalize()
        .unwrap_or_else(|| dir.any_orthonormal_vector());
    let up_ortho = dir.cross(side).normalize();
    let local_y = cross_axis(local_long);
    let local_z = local_long.cross(local_y).normalize();
    let (wy, wz) = if roll_quarter {
        (side, up_ortho)
    } else {
        (up_ortho, -side)
    };
    let world_basis = DMat3::from_cols(dir, wy, wz);
    let local_basis = DMat3::from_cols(local_long, local_y, local_z);
    DQuat::from_mat3(&(world_basis * local_basis.transpose())).normalize()
}

pub(crate) fn support(corners: &[DVec3], turn: DQuat, way: DVec3) -> f64 {
    corners
        .iter()
        .map(|c| (turn * *c).dot(way))
        .fold(0.0, f64::max)
}

pub(crate) fn hit_normal(
    body: Option<EntityId>,
    point: DVec3,
    ray_dir: DVec3,
    up: DVec3,
    connection: &Connection,
) -> DVec3 {
    let Some(id) = body else {
        return up;
    };
    let Some(pose) = connection.poses().get(&id).copied() else {
        return up;
    };
    match connection.kinds.get(&id) {
        Some(Kind::Body(NetShape::Box(half), _)) => {
            let local = pose.orientation.conjugate() * (point - pose.position);
            let ratios = [
                local.x.abs() / half.x.max(1e-6),
                local.y.abs() / half.y.max(1e-6),
                local.z.abs() / half.z.max(1e-6),
            ];
            let k = if ratios[0] >= ratios[1] && ratios[0] >= ratios[2] {
                0
            } else if ratios[1] >= ratios[2] {
                1
            } else {
                2
            };
            let sign = if local[k] >= 0.0 { 1.0 } else { -1.0 };
            (pose.orientation * (DVec3::AXES[k] * sign)).normalize()
        }
        Some(Kind::Structure(frame)) => {
            crate::builder_struct::structure_hit_normal(frame, pose, point, ray_dir, up)
        }
        _ => {
            let out = (point - pose.position).try_normalize().unwrap_or(up);
            if out.dot(ray_dir) > 0.0 { -out } else { out }
        }
    }
}

/// For an elongated timber `id` (stringer, beam, pole), returns `(horiz_long_axis, top_height)`:
/// `top_height` is `Some` when the timber lies horizontally and `point` hits its upper half, so a
/// deck board seats cleanly on top without pixel-hunting a narrow 75 mm top face.
pub(crate) fn timber_hint(
    id: EntityId,
    point: DVec3,
    up: DVec3,
    connection: &Connection,
) -> Option<(DVec3, Option<f64>)> {
    let pose = connection.poses().get(&id).copied()?;
    let shape = match connection.kinds.get(&id)? {
        Kind::Body(shape, _) => shape,
        Kind::Structure(frame) => {
            return crate::builder_struct::structure_timber_hint(frame, pose, point, up);
        }
        _ => return None,
    };
    let corners = shape_corners(shape);
    let (long, len) = long_axis_and_len(&corners);
    if len < 2.2 * cross_radius(&corners, long) {
        return None;
    }
    let world_long = (pose.orientation * long).normalize();
    let horiz = world_long.reject_from(up).try_normalize()?;
    let centre_h = pose.position.dot(up);
    let top = (world_long.dot(up).abs() <= 0.35 && point.dot(up) >= centre_h - 0.01)
        .then(|| centre_h + support(&corners, pose.orientation, up));
    Some((horiz, top))
}

fn draw_box_edges(
    lines: &mut DebugLines,
    centre: DVec3,
    turn: DQuat,
    half: DVec3,
    color: [f32; 4],
) {
    let pts: [DVec3; 8] = std::array::from_fn(|k| {
        let s = |b: usize| if k & b == 0 { -1.0 } else { 1.0 };
        centre + turn * DVec3::new(s(1) * half.x, s(2) * half.y, s(4) * half.z)
    });
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 3),
        (3, 2),
        (2, 0),
        (4, 5),
        (5, 7),
        (7, 6),
        (6, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (i, j) in EDGES {
        lines.line(pts[i], pts[j], color);
    }
}

fn nearest_segment_points(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> (DVec3, DVec3) {
    let (d1, d2, r) = (a.1 - a.0, b.1 - b.0, a.0 - b.0);
    let (aa, ee, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let (c, bb) = (d1.dot(r), d1.dot(d2));
    let denom = aa * ee - bb * bb;
    if denom < 1e-6 * aa * ee {
        let pa = 0.5 * (a.0 + a.1);
        let t = ((pa - b.0).dot(d2) / ee.max(1e-12)).clamp(0.0, 1.0);
        return (pa, b.0 + d2 * t);
    }
    let s = ((bb * f - c * ee) / denom).clamp(0.0, 1.0);
    let t = ((bb * s + f) / ee).clamp(0.0, 1.0);
    let s = ((bb * t - c) / aa).clamp(0.0, 1.0);
    (a.0 + d1 * s, b.0 + d2 * t)
}
