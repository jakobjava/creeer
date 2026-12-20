//! Gold crossing markers at timber contacts within reach: where a nail would go
//! (the fastening hints), drawn over loose parts and built members alike.

use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind, Shape as NetShape};
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;
use creeer_sim::reach;

/// Whether timber-crossing markers should be drawn: only while walking with a
/// non-tool body held in the hands, never in bench focus.
pub fn should_draw_crossings(
    walking: bool,
    carrying: bool,
    tool_in_hand: bool,
    in_bench: bool,
) -> bool {
    walking && carrying && !tool_in_hand && !in_bench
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
    let poses = connection.poses_shared();
    for (&id, pose) in poses.iter() {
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

#[cfg(test)]
mod tests {
    use super::should_draw_crossings;

    #[test]
    fn crossings_only_draw_when_walking_with_a_non_tool_body_outside_bench() {
        for walking in [false, true] {
            for carrying in [false, true] {
                for tool_in_hand in [false, true] {
                    for in_bench in [false, true] {
                        let expected = walking && carrying && !tool_in_hand && !in_bench;
                        assert_eq!(
                            should_draw_crossings(walking, carrying, tool_in_hand, in_bench),
                            expected,
                            "walking={walking} carrying={carrying} tool={tool_in_hand} bench={in_bench}"
                        );
                    }
                }
            }
        }
    }
}
