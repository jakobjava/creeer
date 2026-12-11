//! Blueprint slot occupancy detection, ray/point snapping, and physical hold snapping (ADR-0044).

use crate::draft_site::Drafting;
use crate::draft_snap_geom::{point_to_seg3, ray_blocked_by, ray_to_segment, slot_filled_in};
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
/// Extra placing reach (m) an engaged slot may drift to before the guide lets go past
/// reach: the release side of the capture/release hysteresis, so stepping about at the
/// reach boundary does not flicker the engagement.
const REACH_MARGIN: f64 = 0.35;
/// How far a part's section half-extents may differ from the slot's for the jig seat to
/// accept it (m, per half-extent): a seat cut for one section refuses a part whose section
/// cannot fit it, rolled either way round (a 300 mm sill in a 150x75 mm stringer seat).
const SECTION_TOLERANCE: f64 = 0.02;

impl Drafting {
    /// The held part's guide shape for the jig, but only when a folio is staked
    /// and snapping: with nothing staked there is no slot to guide into, and
    /// computing the shape (for a solid, decoding its spec) every frame while
    /// carrying anything was pure waste. `None` = no jig this frame.
    pub fn guide_shape_for(&self, kind: &Kind) -> Option<(DVec3, DVec3, DVec3, f64)> {
        let staked = self.staked.as_ref()?;
        if !staked.snapping {
            return None;
        }
        crate::held_load::guide_shape(kind)
    }

    /// Lets go of the engaged slot (the part changed, was braced/fine-placed, or the
    /// player steered it away past the release radius).
    pub fn clear_engaged(&mut self) {
        self.engaged = None;
        self.engaged_flush_sign = 0.0;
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
        part_half: DVec3,
        connection: &Connection,
        eye: DVec3,
        ray_origin: DVec3,
        ray_dir: DVec3,
    ) -> Option<(DVec3, DQuat, (usize, usize))> {
        // The Folio may have been edited (renumbering members) since capture: the raw
        // indices below would silently denote the neighbouring member.
        if self.engaged.is_some() && self.engaged_revision != self.pad.revision() {
            self.clear_engaged();
        }
        let staked = self.staked.as_ref().filter(|s| s.snapping)?;
        let sheet = staked
            .active_sheet
            .filter(|&i| i < self.pad.folio.sheets.len());
        let slots = self.cached_slots(staked.origin, sheet);
        let poses = connection.poses();
        let own = connection.own_load();
        let part_centre = centre + turn * part_centre_local;
        let world_long = (turn * local_long).normalize();
        let long_idx = if local_long.x.abs() > 0.5 {
            0
        } else if local_long.y.abs() > 0.5 {
            1
        } else {
            2
        };
        let free = |s: &WorldSlot| !slot_filled_in(s, &connection.kinds, &poses, own);
        let guided = |s: &WorldSlot, flush_sign: f64| {
            let aligned = aligned_turn(s.turn, local_long, turn);
            // The slot's centre is the part's centre: its frame origin sits back from it
            // by the part's own centre offset (a hull's origin need not be its middle).
            let origin = snap_centre_fixed(s, part_len, flush_sign) - aligned * part_centre_local;
            (origin, aligned, (s.sheet, s.member))
        };
        // Engaged: hold until steered/turned away, or another body fills the slot.
        if let Some(id) = self.engaged {
            let slot = slots.iter().find(|s| (s.sheet, s.member) == id);
            let Some(slot) = slot else {
                self.clear_engaged();
                return None;
            };
            let d = point_to_seg3(part_centre, slot.start, slot.end);
            let align = world_long.dot(slot.axis()).abs();
            // Held while the part is within the release radius or the view ray is still
            // on the slot (captured from afar by the ray, it travels in under the aim).
            let (_, _, d_ray) = ray_to_segment(ray_origin, ray_dir, slot.start, slot.end);
            let near = d <= RELEASE_RADIUS || d_ray <= SNAP_RADIUS;
            // One reach law for capture and engagement, keyed to the slot segment (a
            // long slot's far centre is out of reach from its near end, where the hands
            // work): past placing reach + margin the guide lets go, however well aimed.
            let in_reach = point_to_seg3(eye, slot.start, slot.end)
                <= creeer_sim::reach::PLACING + REACH_MARGIN;
            if near
                && align >= RELEASE_ALIGN
                && free(slot)
                && in_reach
                && section_matches(part_half, long_idx, slot)
            {
                // The flush end chosen at capture decides the overhang shift for the
                // whole engagement (a jig seat does not change its mind mid-travel).
                return Some(guided(slot, self.engaged_flush_sign));
            }
            self.clear_engaged();
            if !near && align >= RELEASE_ALIGN && free(slot) {
                // Steered away this frame: stay released (the ray may recapture on a
                // later frame if the player aims back at the slot from afar).
                return None;
            }
        }
        // Capture: nearest reachable free slot — by the view ray first (the player
        // aiming at a slot is the strongest intent, wherever the part is carried),
        // then by the part's centre beside it. (Scoring ray distance against centre
        // distance in one pool let a rail the ray crossed outrank the slot beside
        // the part; ranking centre first let it outrank the slot aimed at dead-on.)
        // Ray capture must see the slot: the game's first hit along the view ray
        // (the held part skipped — it rides in front of the eyes by design) nearer
        // than the slot point is an occluder the geometric test cannot see through.
        let first_hit = connection
            .aim_skipping(ray_origin, ray_dir, creeer_sim::reach::PLACING, own)
            .map(|hit| hit.distance);
        let mut best: Option<((u8, f64), WorldSlot)> = None;
        for s in slots.iter() {
            // Reach is judged to the segment, not its centre: at the near end of a long
            // slot the centre can be metres past placing reach while the part beside the
            // near segment is well within the hands' reach.
            if point_to_seg3(eye, s.start, s.end) > creeer_sim::reach::PLACING || !free(s) {
                continue;
            }
            if world_long.dot(s.axis()).abs() < CAPTURE_ALIGN {
                continue;
            }
            if !section_matches(part_half, long_idx, s) {
                continue;
            }
            let d_centre = point_to_seg3(part_centre, s.start, s.end);
            let (ray_t, _, d_ray) = ray_to_segment(ray_origin, ray_dir, s.start, s.end);
            let by_ray = ray_t > 0.15
                && ray_t <= creeer_sim::reach::PLACING
                && d_ray <= SNAP_RADIUS
                && !ray_blocked_by(first_hit, ray_t);
            let score = if by_ray {
                Some((0_u8, d_ray))
            } else if d_centre <= HOLD_SNAP_RADIUS {
                Some((1_u8, d_centre))
            } else {
                None
            };
            if let Some(score) = score
                && best.as_ref().is_none_or(|(bs, _)| score < *bs)
            {
                best = Some((score, s.clone()));
            }
        }
        let (_, slot) = best?;
        self.engaged = Some((slot.sheet, slot.member));
        self.engaged_revision = self.pad.revision();
        let sign = flush_sign(&slot, part_centre, part_len);
        self.engaged_flush_sign = sign;
        Some(guided(&slot, sign))
    }
}

/// Whether the part's cross-section (its two half-extents across its long axis) matches the
/// slot's section, in either roll: a jig seat accepts the section it was cut for, within a
/// few centimetres of sawn-timber tolerance, and refuses anything bulkier or slimmer.
fn section_matches(part_half: DVec3, long_idx: usize, slot: &WorldSlot) -> bool {
    let p = part_half.to_array();
    let mut part = [p[(long_idx + 1) % 3], p[(long_idx + 2) % 3]];
    part.sort_by(|a, b| a.total_cmp(b));
    let mut seat = [slot.half.y, slot.half.z];
    seat.sort_by(|a, b| a.total_cmp(b));
    (part[0] - seat[0]).abs() <= SECTION_TOLERANCE && (part[1] - seat[1]).abs() <= SECTION_TOLERANCE
}

/// The centre the part is guided to in `slot`: the slot's centre, shifted along it by
/// half any overhang toward the end the part is brought from (flush at that end, the
/// overhang past the far end to saw to the mark); a short part centres in the slot.
fn snap_centre(slot: &WorldSlot, ref_pt: DVec3, part_len: f64) -> DVec3 {
    snap_centre_fixed(slot, part_len, flush_sign(slot, ref_pt, part_len))
}

/// Which end `ref_pt` is nearer, as the flush sign for an overhanging part (+1 flush at
/// the start, -1 at the end; 0 when there is no overhang worth shifting for, m).
fn flush_sign(slot: &WorldSlot, ref_pt: DVec3, part_len: f64) -> f64 {
    if part_len - slot.length <= 0.04 {
        return 0.0;
    }
    let near_start = (ref_pt - slot.start).length_squared() <= (ref_pt - slot.end).length_squared();
    if near_start { 1.0 } else { -1.0 }
}

/// The guided centre for a part of `part_len` in `slot` with a previously chosen flush
/// `sign` (see [`flush_sign`]): the engagement's fixed point, so feeding the guided
/// centre back never reverses the shift.
fn snap_centre_fixed(slot: &WorldSlot, part_len: f64, sign: f64) -> DVec3 {
    let diff = part_len - slot.length;
    let shift = if diff > 0.04 { sign * 0.5 * diff } else { 0.0 };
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

#[cfg(test)]
#[path = "draft_snap_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "draft_snap_tests2.rs"]
mod tests2;
