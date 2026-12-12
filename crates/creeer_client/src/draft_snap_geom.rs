//! Slot occupancy and ray/segment geometry for the staked-outline jig (split from draft_snap for the file-length limit).

use creeer_building::draft::WorldSlot;
use creeer_math::glam::DVec3;
use creeer_net::entity::Kind;

/// Slack (m) in the ray-occlusion test: a first hit within this of the slot point is
/// the seat's own neighbourhood (a built member at the slot), not an occluder.
const OCCLUSION_SLACK: f64 = 0.05;

/// Whether the game's first hit along the view ray (`hit`, m; the held part already
/// skipped by the caller) occludes a slot whose closest point on the ray is at
/// `ray_t` (m): clearly nearer means something stands between the eyes and the
/// slot, so the purely geometric segment test must not capture through it.
pub(crate) fn ray_blocked_by(hit: Option<f64>, ray_t: f64) -> bool {
    hit.is_some_and(|d| d < ray_t - OCCLUSION_SLACK)
}

/// Whether any loose body or built structure member in `poses` already occupies `slot`,
/// ignoring entity `except` (the player's
/// own held part: guided into its slot, it must not read as filling it — the self-disengage
/// that broke the held guide, review blocker 3).
pub fn slot_filled_in(
    slot: &WorldSlot,
    kinds: &std::collections::BTreeMap<creeer_net::entity::EntityId, Kind>,
    poses: &std::collections::BTreeMap<creeer_net::entity::EntityId, creeer_net::interp::Pose>,
    except: Option<creeer_net::entity::EntityId>,
) -> bool {
    let axis = slot.axis();
    for (id, kind) in kinds {
        if Some(*id) == except {
            continue;
        }
        let Some(pose) = poses.get(id) else {
            continue;
        };
        match kind {
            Kind::Body(..) | Kind::Tree(_) | Kind::Solid(_) => {
                if body_fills_slot(slot, kind, pose, Some(*id)) {
                    return true;
                }
            }
            Kind::Structure(frame) => {
                for (&[a, b], &r) in frame.members.iter().zip(&frame.radii) {
                    if r <= 0.0 {
                        continue;
                    }
                    let (Some(na), Some(nb)) =
                        (frame.nodes.get(a as usize), frame.nodes.get(b as usize))
                    else {
                        continue;
                    };
                    let wa = pose.position + pose.orientation * *na;
                    let wb = pose.position + pose.orientation * *nb;
                    let mid = 0.5 * (wa + wb);
                    let along = (wb - wa).try_normalize().unwrap_or(DVec3::X);
                    if along.dot(axis).abs() > 0.94
                        && point_to_seg3(mid, slot.start, slot.end) <= 0.08
                    {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether the loose body `kind` at `pose` occupies `slot`, judged on its shape's extent
/// along the slot (as a seated timber is): its box centre (its frame origin need not be its
/// middle) on the slot's line, its long axis along the slot's, and its length overlapping at
/// least half the slot — so a short or crossed offcut at the centre does not block the jig,
/// and a long part seated flush (centre shifted by half the overhang) does read as built.
/// Every kind that can lie in a slot counts (body, tree part, editable solid alike).
fn body_fills_slot(
    slot: &WorldSlot,
    kind: &Kind,
    pose: &creeer_net::interp::Pose,
    id: Option<creeer_net::entity::EntityId>,
) -> bool {
    // Cheap gate first: a far-away solid must not be decoded just to be discounted.
    if point_to_seg3(pose.position, slot.start, slot.end) > slot.length + 5.0 {
        return false;
    }
    let Some((centre_local, half, _, _)) = crate::held_load::bounds(id, kind) else {
        return false;
    };
    let extents = half.to_array();
    if !extents.iter().all(|v| v.is_finite() && *v >= 0.0) {
        return false;
    }
    let mut axis_idx = 0_usize;
    for i in 1..3 {
        if extents[i] > extents[axis_idx] {
            axis_idx = i;
        }
    }
    let axis = slot.axis();
    let long_world = pose.orientation * DVec3::AXES[axis_idx];
    if long_world.dot(axis).abs() < 0.94 {
        return false;
    }
    let centre = pose.position + pose.orientation * centre_local;
    let rel = centre - slot.start;
    let axial = rel.dot(axis);
    let perp = (rel - axis * axial).length();
    if perp > slot.half.y.max(slot.half.z) + 0.06 {
        return false;
    }
    let hl = extents[axis_idx];
    let overlap = (axial + hl).min(slot.length) - (axial - hl).max(0.0);
    overlap > 0.0 && overlap >= 0.5 * slot.length
}

/// Distance from `p` to the finite 3D segment `a..b`.
pub fn point_to_seg3(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1e-12 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Closest distance between a ray `(origin, dir)` (`dir` unit) and segment `a..b`.
/// Returns `(ray_t, point_on_segment, distance)`.
pub(crate) fn ray_to_segment(origin: DVec3, dir: DVec3, a: DVec3, b: DVec3) -> (f64, DVec3, f64) {
    let u = dir;
    let v = b - a;
    let w = origin - a;
    let bb = v.dot(v);
    if bb < 1e-12 {
        let s = (-w.dot(u)).max(0.0);
        let p = origin + u * s;
        return (s, a, (p - a).length());
    }
    let b_dot = u.dot(v);
    let d = u.dot(w);
    let e = v.dot(w);
    let denom = bb - b_dot * b_dot;
    let (mut s, mut t) = if denom.abs() < 1e-12 {
        // Parallel (sighting along the segment): the closest pair is an endpoint
        // of one side against the other — the origin against the segment, or a
        // segment end projected on the ray. Returning ray_t = 0 here (the old
        // behaviour) missed a dead-on collinear aim entirely.
        let mut best: Option<(f64, f64, f64)> = None;
        let mut consider = |s: f64, t: f64| {
            let dist2 = (origin + u * s - (a + v * t)).length_squared();
            if best.is_none_or(|(bd, _, _)| dist2 < bd) {
                best = Some((dist2, s, t));
            }
        };
        for (t_end, p) in [(0.0, a), (1.0, b)] {
            consider(((p - origin).dot(u)).max(0.0), t_end);
        }
        consider(0.0, ((origin - a).dot(v) / bb).clamp(0.0, 1.0));
        let (_, s, t) = best.expect("three candidates considered");
        (s, t)
    } else {
        ((b_dot * e - bb * d) / denom, (e - b_dot * d) / denom)
    };
    if s < 0.0 {
        s = 0.0;
        t = (e / bb).clamp(0.0, 1.0);
    } else if t < 0.0 {
        t = 0.0;
        s = (-d).max(0.0);
    } else if t > 1.0 {
        t = 1.0;
        s = (b_dot - d).max(0.0);
    }
    let ray_pt = origin + u * s;
    let seg_pt = a + v * t;
    (s, seg_pt, (ray_pt - seg_pt).length())
}
