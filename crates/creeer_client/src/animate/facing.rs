//! Facing and turning (2026-12-10, ADR-0023 amended): where the person faces, and how the
//! pelvis, trunk and head get there. A person looks first: the head turns towards what takes
//! their attention, the trunk follows within the back's twist, and only what is left beyond
//! both turns the pelvis, stepping the feet round. The pelvis turns at most a person's rate
//! for the way of moving (walking, or turning on the spot), reaching its rate smoothly and
//! settling without overshoot; the trunk and head follow their shares as critically damped
//! springs, so a flick of the mouse leads with the head and the body arrives behind it. The
//! twist shares are the ragdoll's own joint limits (`bones::joint_twist`, Law 4).
//!
//! Angles are signed about the body's up, on the shortest arc: turning the long way round
//! across ±180° cannot happen, and an exactly opposite way (a 180° flick) turns the way the
//! pelvis was already turning, else deterministically one way. (Before, the heading was a
//! vector lerped towards the way wanted: exactly opposite it never turned at all, and near
//! opposite it crawled then whipped, while the whole body including the planted feet spun
//! with it.)

use super::State;
use super::skeleton::{BACK, NECK};
use super::stop;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// The pelvis's most yaw rate at a walk (rad/s): a person cornering at a walk yaws of the
/// order of 1–2 rad/s; 3 leaves room for a tight corner at a run without the body lagging a
/// stride behind the way it travels. Between standing and walking it scales with the speed
/// (`face`): the pelvis can only yaw as fast as the steps carry it round.
const TURN_WALK: f64 = 3.0;
/// The pelvis's most yaw rate turning on the spot (rad/s): people turn half round in 1.5 s when
/// quick and 2 s at ease (Khobkhun and Thanakamchokchai 2023), the feet set down turned into
/// the turn (`stop.rs`), which hold it back where they must.
const TURN_STAND: f64 = 2.8;
/// The speed at which the pelvis turns at a walk's rate (m/s), and at which it no longer
/// leaves a side glance to the head and trunk alone (below it, the comfortable twist). A
/// shuffle's pace: under it the body is effectively turning on the spot.
pub(super) const WALKING: f64 = 0.6;
/// How fast the pelvis's yaw rate follows the rate its error asks for (1/s), and the gain of
/// that ask (rad/s per rad of error): together critically damped (gain² is half the square of
/// the follow), so the pelvis settles on its way without overshooting it.
const RATE_FOLLOW: f64 = 12.0;
const RATE_GAIN: f64 = 6.0;
/// The trunk and head twists' springs (1/s, critically damped, stepped exactly as in
/// `hips.rs`): a gaze shift's head turn is over in a few tenths of a second (peak rates of
/// hundreds of degrees a second on a large shift, Guitton and Volle 1987), the trunk's slower.
const BACK_SPRING: f64 = 8.0;
const HEAD_SPRING: f64 = 12.0;
/// Below this speed a person stands (m/s): the way travelled no longer takes the attention.
pub(super) const STILL: f64 = 0.15;
/// The pelvis has come square to the way looked within this (rad: 3°).
const SQUARE: f64 = 0.05;
/// Standing holding something, the pelvis follows the way held only beyond this (rad, 30°):
/// within it the arms reach aside to the load, as before (was `holding.rs`'s FACING).
pub(super) const LOAD_DEADBAND: f64 = 0.52;

/// Gone down farther than this for something (m), the pelvis turns all the way to it.
const LOW: f64 = 0.3;
/// Bent to what the free hand steadies, the pelvis follows it only beyond this (rad: 20°); and
/// nearer than this to its middle (m), what it stands over has no way to face.
const WORK_DEADBAND: f64 = 0.35;
const UNDERFOOT: f64 = 0.15;

/// The signed angle about `up` from `from` to `to` (rad, −π to π, both across `up`): the
/// shortest turn. Exactly opposite (`to` against `from`) the sign of `tie` (the way already
/// turning) decides, so the turn goes on the way it began instead of nowhere.
pub(super) fn signed_angle(up: DVec3, from: DVec3, to: DVec3, tie: f64) -> f64 {
    let (s, c) = (from.cross(to).dot(up), from.dot(to));
    if s.abs() < 1e-12 && c < 0.0 {
        return if tie < 0.0 {
            -std::f64::consts::PI
        } else {
            std::f64::consts::PI
        };
    }
    det::atan2(s, c)
}

/// A joint's twist limit one way (rad): the ragdoll's, symmetric as given.
pub(super) fn twist_most(joint: usize) -> f64 {
    bones::joint_twist(joint).map_or(0.0, |(lo, hi)| lo.abs().max(hi))
}

/// One critically damped spring stepped exactly over `dt` (`hips.rs`'s pattern): `(value,
/// rate)` in `state` at `slot`, pulled to `want` at rate `omega` (1/s).
fn spring(state: &mut [f64; 4], slot: usize, want: f64, omega: f64, dt: f64) {
    let (e, v) = (state[slot] - want, state[slot + 1]);
    let (c, decay) = (v + omega * e, det::exp(-omega * dt));
    state[slot] = want + (e + c * dt) * decay;
    state[slot + 1] = (v - omega * c * dt) * decay;
}

impl State {
    /// What takes the attention: what the free hand steadies, else where the eyes look (one's own body, first or third person:
    /// strafing and backpedalling keep facing the view), else the way travelled `along` at
    /// `speed`, else what is held (past [`LOAD_DEADBAND`]) from `centre`.
    pub(super) fn attention(
        &self,
        up: DVec3,
        speed: f64,
        along: DVec3,
        centre: DVec3,
    ) -> (Option<DVec3>, f64) {
        if let Some(at) = self.steady.at_work() {
            // Bent over what it works on it stays turned to it: its eyes are above it or past
            // it then, and the way they look on the horizon goes round behind.
            let way = (at - centre).reject_from(up);
            (Some(way).filter(|w| w.length() > UNDERFOOT), WORK_DEADBAND)
        } else if self
            .looking
            .is_some_and(|w| w.reject_from(up).length_squared() > 1e-12)
        {
            (self.looking, 0.0)
        } else if speed > STILL {
            (Some(along), 0.0)
        } else if let Some(load) = self.held.as_ref().filter(|_| self.holding) {
            (Some(load.held() - centre), LOAD_DEADBAND)
        } else {
            (None, 0.0)
        }
    }

    /// Face `want` (a way on the horizon, if anything takes the attention: where the eyes look,
    /// else the way travelled, else what is held) at ground speed `speed` (m/s), `dt` after the
    /// last frame: the head leads within its twist, the trunk within the back's, and the pelvis
    /// turns the rest at its most rate for the speed, the error shrunk by `deadband` first (for
    /// a held load: the pelvis holds until the way held is well off the front). Standing, the
    /// pelvis leaves a side glance to a comfortable half of the twists and only turns what is
    /// past it, so it comes round for a sustained look but squares away for a glance; walking,
    /// it aligns with the way taken and the twists are transient. With nothing wanted, the
    /// twists come back to square and the pelvis holds where it faces.
    pub(super) fn face(
        &mut self,
        up: DVec3,
        want: Option<DVec3>,
        speed: f64,
        deadband: f64,
        dt: f64,
    ) {
        // The heading across the body's up (it may have been left along a changed up).
        self.heading = (self.heading - up * self.heading.dot(up))
            .try_normalize()
            .unwrap_or(self.heading);
        let (back_most, neck_most) = (twist_most(BACK), twist_most(NECK));
        let (mut back_want, mut neck_want) = (0.0, 0.0);
        self.turning_to = 0.0;
        let (before, mut left) = (self.heading, None);
        if let Some(want) = want.and_then(|w| w.reject_from(up).try_normalize()) {
            let err = signed_angle(up, self.heading, want, self.pelvis_rate);
            // Past the deadband, the head takes its share first, then the trunk, then the pelvis
            // turns what is left of the way.
            let err = (err.abs() - deadband).max(0.0).copysign(err);
            left = Some(err);
            back_want = err.clamp(-back_most, back_most);
            neck_want = (err - back_want).clamp(-neck_most, neck_most);
            // What the pelvis itself must turn: past a comfortable share of the twists when
            // standing (gone by a shuffle's pace), all of it walking.
            let comfort = 0.5 * (back_most + neck_most) * (1.0 - (speed / WALKING).clamp(0.0, 1.0));
            // Once it turns, it comes all the way round, as people square up to what they turn
            // to: left at the comfortable share, every further glance that way took another
            // step (2026-12-21, the user: "the feet and the legs also keep moving").
            // Nor does anyone go down to the ground for something twisted aside from it (the hand
            // stopped 3 cm short of it, one time in twenty).
            let low = (self.working.at.filter(|_| self.working.on)).is_some_and(|w| w.down > LOW);
            let square = self.squaring || low;
            self.squaring = err.abs() > if square { SQUARE } else { comfort };
            let comfort = if self.squaring { 0.0 } else { comfort };
            let excess = err - err.clamp(-comfort, comfort);
            self.turning_to = excess;
            let most = TURN_STAND + (TURN_WALK - TURN_STAND) * (speed / 1.4).clamp(0.0, 1.0);
            let asked = (excess * RATE_GAIN).clamp(-most, most);
            let lag = 1.0 - det::exp(-RATE_FOLLOW * dt);
            self.pelvis_rate += (asked - self.pelvis_rate) * lag;
            // Turn by the rate, never past the excess: the pelvis settles on its way.
            let mut step = self.pelvis_rate * dt;
            if excess.abs() < step.abs() && excess.signum() == step.signum() {
                step = excess;
                self.pelvis_rate = if dt > 0.0 { step / dt } else { 0.0 };
            }
            if step != 0.0 {
                self.heading = (DQuat::from_axis_angle(up, step) * self.heading).normalize();
            }
        } else {
            self.pelvis_rate *= det::exp(-RATE_FOLLOW * dt);
        }
        // The pelvis waits at a planted foot's hip twist for the foot to step round
        // (`stop.rs`): it cannot outrun the feet it turns over, standing or walking (in a
        // walking turn the head and trunk lead into the corner while the pelvis waits for
        // the stepping foot).
        if let Some(feet) = &self.feet {
            self.heading = stop::within_pivot(feet, self.heading, up);
        }
        // Coming round under a trunk already twisted that way, the pelvis untwists it: the trunk
        // stays at the way faced, not carried on past it and back (what it carries with it).
        let turned = signed_angle(up, before, self.heading, 0.0);
        if let Some(left) = left {
            let left = left - turned;
            let past = (self.twist[0] - left) * turned.signum();
            if self.twist[0] * turned > 0.0 && past > 0.0 {
                self.twist[0] -= turned.signum() * past.min(turned.abs());
                self.twist[1] = -turned / dt.max(1e-6);
            }
        }
        spring(&mut self.twist, 0, back_want, BACK_SPRING, dt);
        spring(&mut self.twist, 2, neck_want, HEAD_SPRING, dt);
    }
}

/// The trunk and head turned by their twists `twist` (rad, about the model's up, in their
/// parents' frames): the head leads, the trunk follows, the pelvis is where the feet step
/// round to. A free function over a copied state: `pose` holds the feet borrowed while it runs.
pub(super) fn turned(twist: [f64; 4], turns: &mut [DQuat; 14]) {
    turns[BACK] = DQuat::from_axis_angle(DVec3::Y, twist[0]) * turns[BACK];
    turns[NECK] = DQuat::from_axis_angle(DVec3::Y, twist[2]) * turns[NECK];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_about_turn_takes_the_shortest_way_and_never_sticks() {
        let up = DVec3::Y;
        // Exactly opposite, still: a deterministic way round (not the lerp's standstill).
        let turn = signed_angle(up, DVec3::Z, -DVec3::Z, 0.0);
        assert!((turn - std::f64::consts::PI).abs() < 1e-12, "{turn}");
        // Opposite but already turning the other way: on the way it began.
        let turn = signed_angle(up, DVec3::Z, -DVec3::Z, -1.0);
        assert!((turn + std::f64::consts::PI).abs() < 1e-12, "{turn}");
        // Across the ±180 seam the short way (20°, not 340°).
        let (s, c) = det::sin_cos(170.0f64.to_radians());
        let a = DVec3::new(s, 0.0, c);
        let (s, c) = det::sin_cos(-170.0f64.to_radians());
        let b = DVec3::new(s, 0.0, c);
        let turn = signed_angle(up, a, b, 0.0);
        assert!((turn - 20.0f64.to_radians()).abs() < 1e-9, "{turn}");
        // The twists are the ragdoll's own: back a ball's ±0.5, neck ±1.0.
        assert!((twist_most(BACK) - 0.5).abs() < 1e-12);
        assert!((twist_most(NECK) - 1.0).abs() < 1e-12);
    }
}
