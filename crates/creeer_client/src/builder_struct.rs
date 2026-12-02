//! Structure-member surface normal and alignment hints for [`crate::builder::Builder`].
//!
//! Once a plank or pole is fastened, its entity becomes a `Kind::Structure(frame)`. Placing
//! subsequent planks, deck boards, or loads onto it needs the exact hit member's face normal
//! and top surface (not node 0's origin, which sits at one end of the plank).

use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::entity::Frame;
use creeer_net::interp::Pose;

/// World-space geometry of one structure member nearest a ray hit point.
struct HitMember {
    centre: DVec3,
    turn: DQuat,
    axis: DVec3,
    /// Exact box half-extents `(half_len, hy, hz)` for rectangular timber, or `None` for round.
    box_half: Option<DVec3>,
    radius: f64,
}

/// Finds the non-joint member of `frame` (at `pose`) whose surface is nearest `point`.
fn nearest_member(frame: &Frame, pose: Pose, point: DVec3) -> Option<HitMember> {
    let mut best: Option<(f64, HitMember)> = None;
    for (k, (&[a, b], &radius)) in frame.members.iter().zip(&frame.radii).enumerate() {
        if radius <= 0.0 {
            continue;
        }
        let (Some(na), Some(nb)) = (frame.nodes.get(a as usize), frame.nodes.get(b as usize))
        else {
            continue;
        };
        let (wa, wb) = (
            pose.position + pose.orientation * *na,
            pose.position + pose.orientation * *nb,
        );
        let along = wb - wa;
        let len = along.length();
        let Some(x) = (len > 1e-6).then(|| along / len) else {
            continue;
        };
        let centre = 0.5 * (wa + wb);
        let (turn, box_half, dist) =
            if let Some(([hy, hz], y_local)) = frame.boxes.get(k).copied().flatten() {
                let yh = pose.orientation * y_local;
                let y = (yh - x * yh.dot(x))
                    .try_normalize()
                    .unwrap_or_else(|| x.any_orthonormal_vector());
                let turn = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y)));
                let half = DVec3::new(0.5 * len, hy, hz);
                let local = turn.conjugate() * (point - centre);
                let clamped = local.clamp(-half, half);
                // Distance to the box surface (0 on the surface; outside distance + slight inside penalty).
                let outside = (local - clamped).length();
                let inside = if outside == 0.0 {
                    (half.x - local.x.abs())
                        .min(half.y - local.y.abs())
                        .min(half.z - local.z.abs())
                } else {
                    0.0
                };
                (turn, Some(half), outside + inside)
            } else {
                let t = ((point - wa).dot(along) / (len * len)).clamp(0.0, 1.0);
                let closest = wa + along * t;
                let d = ((point - closest).length() - radius).abs();
                let y = x.any_orthonormal_vector();
                let turn = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y)));
                (turn, None, d)
            };
        if best.as_ref().is_none_or(|(bd, _)| dist < *bd) {
            best = Some((
                dist,
                HitMember {
                    centre,
                    turn,
                    axis: x,
                    box_half,
                    radius,
                },
            ));
        }
    }
    best.map(|(_, m)| m)
}

/// Exact outward surface normal at `point` on a built `Kind::Structure`.
pub(crate) fn structure_hit_normal(
    frame: &Frame,
    pose: Pose,
    point: DVec3,
    ray_dir: DVec3,
    up: DVec3,
) -> DVec3 {
    let Some(m) = nearest_member(frame, pose, point) else {
        return up;
    };
    if let Some(half) = m.box_half {
        let local = m.turn.conjugate() * (point - m.centre);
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
        return (m.turn * (DVec3::AXES[k] * sign)).normalize();
    }
    let out = (point - m.centre)
        .reject_from(m.axis)
        .try_normalize()
        .unwrap_or(up);
    if out.dot(ray_dir) > 0.0 { -out } else { out }
}

/// Timber alignment & top-surface hint `(horiz_axis, top_height)` for a built `Kind::Structure`.
pub(crate) fn structure_timber_hint(
    frame: &Frame,
    pose: Pose,
    point: DVec3,
    up: DVec3,
) -> Option<(DVec3, Option<f64>)> {
    let m = nearest_member(frame, pose, point)?;
    let horiz = m.axis.reject_from(up).try_normalize()?;
    let centre_h = m.centre.dot(up);
    let reach_up = match m.box_half {
        Some(h) => {
            let lu = m.turn.conjugate() * up;
            lu.x.abs() * h.x + lu.y.abs() * h.y + lu.z.abs() * h.z
        }
        None => m.radius,
    };
    let top = (m.axis.dot(up).abs() <= 0.35 && point.dot(up) >= centre_h - 0.01)
        .then_some(centre_h + reach_up);
    Some((horiz, top))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stringer_frame() -> (Frame, Pose) {
        // 3 m stringer on edge along X, split into 3 × 1 m elements, node 0 at x = 0.
        let frame = Frame {
            nodes: vec![
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(1.0, 0.0, 0.0),
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(3.0, 0.0, 0.0),
            ],
            members: vec![[0, 1], [1, 2], [2, 3]],
            radius: 0.075,
            radii: vec![0.075, 0.075, 0.075],
            boxes: vec![
                Some(([0.075, 0.0375], DVec3::Y)),
                Some(([0.075, 0.0375], DVec3::Y)),
                Some(([0.075, 0.0375], DVec3::Y)),
            ],
        };
        let pose = Pose {
            position: DVec3::new(2.5, 0.075, 0.0),
            orientation: DQuat::IDENTITY,
        };
        (frame, pose)
    }

    #[test]
    fn nailed_stringer_top_hit_gives_up_normal_and_exact_top_height() {
        let (frame, pose) = stringer_frame();
        // Aim at midspan top (x = 4.0, y = 0.15, z = 0.0) — 1.5 m away from node 0!
        let pt = DVec3::new(4.0, 0.15, 0.0);
        let n = structure_hit_normal(&frame, pose, pt, DVec3::NEG_Y, DVec3::Y);
        assert!(n.dot(DVec3::Y) > 0.999, "expected +Y normal, got {n}");
        let (horiz, top) = structure_timber_hint(&frame, pose, pt, DVec3::Y).expect("hint");
        assert!(horiz.dot(DVec3::X).abs() > 0.999);
        assert!((top.expect("top") - 0.15).abs() < 1e-9);
    }

    #[test]
    fn nailed_stringer_side_hit_gives_side_normal() {
        let (frame, pose) = stringer_frame();
        let pt = DVec3::new(4.0, 0.075, 0.0375);
        let n = structure_hit_normal(&frame, pose, pt, DVec3::NEG_Z, DVec3::Y);
        assert!(n.dot(DVec3::Z) > 0.999, "expected +Z normal, got {n}");
    }
}
