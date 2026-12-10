//! Blueprint slot occupancy detection, ray/point snapping, and physical hold snapping (ADR-0044).

use crate::draft_site::Drafting;
use creeer_building::draft::WorldSlot;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::Kind;
use creeer_server::client::Connection;

/// Maximum distance from the view ray to a blueprint slot segment to capture the guide
/// (m), with the slot within placing reach of the eyes: aiming the crosshair at (or near)
/// the staked slot while carrying the part engages the jig from whatever distance the
/// player naturally aims from, not only when the part is already beside the slot.
pub const SNAP_RADIUS: f64 = 0.35;
/// Maximum distance from the held part's centre to a slot segment to capture by proximity
/// (m), for when the view is not on the slot (looking along the part, at the ground).
pub const HOLD_SNAP_RADIUS: f64 = 0.45;
/// How far the held part's centre may move from the slot segment before the guide lets go
/// (m): past the capture radius, so engagement does not flicker at the boundary (a jig's
/// capture/release hysteresis, as in connector snap rings).
const RELEASE_RADIUS: f64 = 0.70;
/// Least alignment of the part's long axis with the slot axis to capture (cosine, 35°):
/// a part brought near the slot cocked across it is not wrenched round; turned to it, it is.
const CAPTURE_ALIGN: f64 = 0.82;
/// Alignment below which an engaged guide lets go (cosine, 60°).
const RELEASE_ALIGN: f64 = 0.5;

impl Drafting {
    /// Lets go of the engaged slot (the part changed, was braced/fine-placed, or the
    /// player steered it away past the release radius).
    pub fn clear_engaged(&mut self) {
        self.engaged = None;
    }

    /// Guides a physically held part's target pose `(centre, turn)` (its frame origin and
    /// turn, as aimed) into its staked slot, as a jig guides a workpiece: capture when the
    /// part's centre comes within [`HOLD_SNAP_RADIUS`] of the slot segment or the view ray
    /// passes within [`SNAP_RADIUS`] of it (the slot within placing reach of the eyes, the
    /// part turned to it within [`CAPTURE_ALIGN`]), then hold the slot pose until the part
    /// is steered past [`RELEASE_RADIUS`] or turned away past [`RELEASE_ALIGN`]. The guide
    /// pose is continuous: the hands' law steps to it at their speed, so capture and
    /// release are motions, never pops; letting go there settles the part flush in the
    /// slot (its velocity is the plan's, ~nothing when seated). The player's own held part
    /// never counts as filling its slot. Returns `(origin, turn, slot_id)` to hold.
    #[allow(clippy::too_many_arguments)]
    pub fn snap_hold(
        &mut self,
        centre: DVec3,
        turn: DQuat,
        local_long: DVec3,
        part_centre_local: DVec3,
        part_len: f64,
        connection: &Connection,
        eye: DVec3,
        ray_origin: DVec3,
        ray_dir: DVec3,
    ) -> Option<(DVec3, DQuat, (usize, usize))> {
        let staked = self.staked.as_ref().filter(|s| s.snapping)?;
        let sheet = staked
            .active_sheet
            .filter(|&i| i < self.pad.folio.sheets.len());
        let slots = self.pad.folio.world_slots(staked.origin, sheet);
        let poses = connection.poses();
        let own = connection.own_load();
        let part_centre = centre + turn * part_centre_local;
        let world_long = (turn * local_long).normalize();
        let free = |s: &WorldSlot| !slot_filled_in(s, &connection.kinds, &poses, own);
        let guided = |s: &WorldSlot| {
            let aligned = aligned_turn(s.turn, local_long, turn);
            // The slot's centre is the part's centre: its frame origin sits back from it
            // by the part's own centre offset (a hull's origin need not be its middle).
            let origin = snap_centre(s, part_centre, part_len) - aligned * part_centre_local;
            (origin, aligned, (s.sheet, s.member))
        };
        // Engaged: hold until steered/turned away, or another body fills the slot.
        if let Some(id) = self.engaged {
            let slot = slots.iter().find(|s| (s.sheet, s.member) == id);
            let Some(slot) = slot else {
                self.engaged = None;
                return None;
            };
            let d = point_to_seg3(part_centre, slot.start, slot.end);
            let align = world_long.dot(slot.axis()).abs();
            // Held while the part is within the release radius or the view ray is still
            // on the slot (captured from afar by the ray, it travels in under the aim).
            let (_, _, d_ray) = ray_to_segment(ray_origin, ray_dir, slot.start, slot.end);
            let near = d <= RELEASE_RADIUS || d_ray <= SNAP_RADIUS;
            if near && align >= RELEASE_ALIGN && free(slot) {
                return Some(guided(slot));
            }
            self.engaged = None;
            if !near && align >= RELEASE_ALIGN && free(slot) {
                // Steered away this frame: stay released (the ray may recapture on a
                // later frame if the player aims back at the slot from afar).
                return None;
            }
        }
        // Capture: nearest reachable free slot — by the part's centre first (the part
        // already there is the strongest intent), then by the view ray. (Scoring ray
        // distance against centre distance directly let a rail the ray merely crossed
        // outrank the slot the part was beside.)
        let mut best: Option<((u8, f64), WorldSlot)> = None;
        for s in slots {
            if (s.centre - eye).length() > creeer_sim::reach::PLACING || !free(&s) {
                continue;
            }
            if world_long.dot(s.axis()).abs() < CAPTURE_ALIGN {
                continue;
            }
            let d_centre = point_to_seg3(part_centre, s.start, s.end);
            let (ray_t, _, d_ray) = ray_to_segment(ray_origin, ray_dir, s.start, s.end);
            let by_ray =
                ray_t > 0.15 && ray_t <= creeer_sim::reach::PLACING && d_ray <= SNAP_RADIUS;
            let score = if d_centre <= HOLD_SNAP_RADIUS {
                Some((0_u8, d_centre))
            } else if by_ray {
                Some((1_u8, d_ray))
            } else {
                None
            };
            if let Some(score) = score
                && best.as_ref().is_none_or(|(bs, _)| score < *bs)
            {
                best = Some((score, s));
            }
        }
        let (_, slot) = best?;
        self.engaged = Some((slot.sheet, slot.member));
        Some(guided(&slot))
    }
}

/// The centre the part is guided to in `slot`: the slot's centre, shifted along it by
/// half any overhang toward the end the part is brought from (flush at that end, the
/// overhang past the far end to saw to the mark); a short part centres in the slot.
fn snap_centre(slot: &WorldSlot, ref_pt: DVec3, part_len: f64) -> DVec3 {
    let diff = part_len - slot.length;
    let shift = if diff > 0.04 {
        let near_start =
            (ref_pt - slot.start).length_squared() <= (ref_pt - slot.end).length_squared();
        if near_start { 0.5 * diff } else { -0.5 * diff }
    } else {
        0.0
    };
    slot.centre + slot.axis() * shift
}

/// The turn seated in `slot_turn`'s frame nearest `current`, the part's long axis
/// (`local_long` in its frame) along the slot's axis either way: the four rolls about the
/// axis (the section's flat/on-edge seats) in both directions, closest first.
fn aligned_turn(slot_turn: DQuat, local_long: DVec3, current: DQuat) -> DQuat {
    use std::f64::consts::{FRAC_PI_2, PI};
    let base = DQuat::from_rotation_arc(local_long, DVec3::X);
    let mut best = slot_turn;
    let mut best_dot = -1.0_f64;
    for flip in [DQuat::IDENTITY, DQuat::from_rotation_y(PI)] {
        for k in 0..4 {
            #[allow(clippy::cast_precision_loss)] // a quarter turn count
            let roll = DQuat::from_axis_angle(DVec3::X, k as f64 * FRAC_PI_2);
            let q = (slot_turn * flip * roll * base).normalize();
            let d = q.dot(current).abs();
            if d > best_dot {
                (best, best_dot) = (q, d);
            }
        }
    }
    best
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
            Kind::Body(_, _) => {
                if (pose.position - slot.centre).length() <= 0.12 {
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
fn ray_to_segment(origin: DVec3, dir: DVec3, a: DVec3, b: DVec3) -> (f64, DVec3, f64) {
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
        (0.0, (e / bb).clamp(0.0, 1.0))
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

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_building::draft::Folio;
    use creeer_math::Frame64;

    #[test]
    fn snap_centre_aligns_overhang_and_exact_lengths() {
        let folio = Folio::starter_footbridge();
        let slot = folio.world_slots(Frame64::IDENTITY, Some(0))[0].clone();
        // Exact 3.0 m stringer: centred.
        assert!((snap_centre(&slot, slot.centre, 3.0) - slot.centre).length() < 1e-9);
        // Longer 3.6 m timber brought from the start: flush to the start (its centre
        // half the 0.60 m overhang on from the slot's centre, along the axis).
        let over = snap_centre(&slot, slot.start, 3.6);
        assert!((over - (slot.centre + slot.axis() * 0.3)).length() < 1e-9);
        // Shorter: centred.
        assert!((snap_centre(&slot, slot.start, 2.0) - slot.centre).length() < 1e-9);
    }

    /// A drafting with the starter folio staked at the identity origin, and a bare
    /// connection (nothing in view): slot 0 is the 3 m stringer along +X at y = 0.075.
    fn staked() -> (Drafting, WorldSlot, Connection) {
        let (end, _server) = creeer_net::link::memory();
        let connection = Connection::memory(end, "test", 0);
        let mut drafting = Drafting::default();
        drafting.pad.folio = Folio::starter_footbridge();
        drafting.staked = Some(crate::draft_site::StakedFolio {
            origin: Frame64::IDENTITY,
            active_sheet: Some(0),
            snapping: true,
        });
        let slot = drafting.pad.folio.world_slots(Frame64::IDENTITY, Some(0))[0].clone();
        (drafting, slot, connection)
    }

    #[test]
    fn the_guide_captures_by_ray_and_holds_until_steered_away() {
        let (mut drafting, slot, connection) = staked();
        let eye = slot.centre + DVec3::new(0.0, 0.4, 1.6);
        let ray_dir = (slot.centre - eye).normalize();
        // Aligned part at the slot centre, aimed at the slot from 1.65 m: captured by
        // the ray, engaged, and still engaged converged into the slot (centre on the
        // segment) — the guide must not drop off as the part arrives.
        let got = drafting.snap_hold(
            slot.centre,
            slot.turn,
            DVec3::X,
            DVec3::ZERO,
            slot.length,
            &connection,
            eye,
            eye,
            ray_dir,
        );
        let (centre, turn, id) = got.expect("captured");
        assert_eq!(id, (0, 0));
        assert_eq!(drafting.engaged, Some((0, 0)));
        assert!((centre - slot.centre).length() < 1e-9);
        assert!(turn.angle_between(slot.turn) < 1e-9);
        // Steered 0.5 m off the segment (past capture, within release): still held.
        let off = slot.centre + DVec3::new(0.0, 0.0, 0.5);
        assert!(
            drafting
                .snap_hold(
                    off,
                    slot.turn,
                    DVec3::X,
                    DVec3::ZERO,
                    slot.length,
                    &connection,
                    eye,
                    eye,
                    ray_dir
                )
                .is_some(),
            "hysteresis holds the engagement"
        );
        // Steered 0.9 m off: released, and stays released this frame.
        let away = slot.centre + DVec3::new(0.0, 0.0, 0.9);
        assert!(
            drafting
                .snap_hold(
                    away,
                    slot.turn,
                    DVec3::X,
                    DVec3::ZERO,
                    slot.length,
                    &connection,
                    eye,
                    eye,
                    (away - eye).normalize()
                )
                .is_none()
        );
        assert_eq!(drafting.engaged, None);
    }

    #[test]
    fn the_guide_ignores_a_misaligned_part_and_an_unreachable_slot() {
        let (mut drafting, slot, connection) = staked();
        let eye = slot.centre + DVec3::new(0.0, 0.4, 1.6);
        let ray_dir = (slot.centre - eye).normalize();
        // Turned 90° across the slot: no capture, however close and well aimed.
        let cross = DQuat::from_axis_angle(DVec3::Y, std::f64::consts::FRAC_PI_2) * slot.turn;
        assert!(
            drafting
                .snap_hold(
                    slot.centre,
                    cross,
                    DVec3::X,
                    DVec3::ZERO,
                    slot.length,
                    &connection,
                    eye,
                    eye,
                    ray_dir
                )
                .is_none()
        );
        assert_eq!(drafting.engaged, None);
        // Aligned and aimed dead-on, but the slot is beyond placing reach of the eyes
        // (4 m): the hands cannot bring a part there, so the jig does not engage.
        let far_eye = slot.centre + DVec3::new(0.0, 0.0, 4.0);
        assert!(
            drafting
                .snap_hold(
                    slot.centre,
                    slot.turn,
                    DVec3::X,
                    DVec3::ZERO,
                    slot.length,
                    &connection,
                    far_eye,
                    far_eye,
                    (slot.centre - far_eye).normalize()
                )
                .is_none()
        );
        assert_eq!(drafting.engaged, None);
    }

    #[test]
    fn a_slot_is_not_filled_by_the_held_part_itself() {
        // (Review blocker 3: the held part converging read as filling its own slot and
        // switched the guide off.)
        let (_, slot, _) = staked();
        let id = creeer_net::entity::EntityId(7);
        let matter = creeer_net::entity::Matter {
            mass: 14.0,
            friction: 0.6,
            restitution: 0.1,
            surface: [1e9, 0.3, 0.002],
            predicted: false,
            colour: None,
        };
        let kinds = std::collections::BTreeMap::from([(
            id,
            Kind::Body(
                creeer_net::entity::Shape::Box(DVec3::new(1.5, 0.075, 0.0375)),
                matter,
            ),
        )]);
        let poses = std::collections::BTreeMap::from([(
            id,
            creeer_net::interp::Pose {
                position: slot.centre,
                orientation: slot.turn,
            },
        )]);
        assert!(
            slot_filled_in(&slot, &kinds, &poses, None),
            "filled by a body there"
        );
        assert!(
            !slot_filled_in(&slot, &kinds, &poses, Some(id)),
            "not filled by the held part itself"
        );
    }

    #[test]
    fn ray_to_segment_hits_midair_rail() {
        let (t, pt, d) = ray_to_segment(
            DVec3::new(0.0, 1.5, 2.0),
            DVec3::NEG_Z,
            DVec3::new(-1.5, 1.5, 0.0),
            DVec3::new(1.5, 1.5, 0.0),
        );
        assert!((t - 2.0).abs() < 1e-9);
        assert!(d < 1e-9);
        assert!((pt - DVec3::new(0.0, 1.5, 0.0)).length() < 1e-9);
    }
}
