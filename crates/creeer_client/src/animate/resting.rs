//! The left hand laid flat on what the right works at, holding it down: how it comes there and
//! goes back. It is led by the hand, up from the side, in over the bench from the left and down
//! on the wood, as a person's, so it is seen to come and never crosses the face. (Blended from
//! hanging to lying while the head came down, the sleeve went through the eyes; the user,
//! 2026-12-24: "why does it fly through my face".)

use super::State;
use super::arms::{Bent, Reached, arm_reach};
use super::hands::Hold;
use super::holding::blend_arm;
use super::skeleton::SHOULDER;
use super::wrist::within_range;
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_sim::character::bones;

/// The free hand, and its segment.
const LEFT: usize = 1;
const HAND: usize = 11;
const ARM: [usize; 3] = [9, 10, HAND];
/// How long it takes to come and to go back (s), once the eyes have leant in so far (of 1).
const COMES: f64 = 0.55;
const LEAVES: f64 = 0.4;
const LEANT: f64 = 0.35;
/// The way there: past a point this far over where it lies, out to the left and back (m).
const PAST: DVec3 = DVec3::new(0.10, 0.20, 0.08);
/// The share of the way in which the arm takes over from how it hung.
const TAKES: f64 = 0.35;
/// How soon it slides along with the work (1/s).
const SLIDES: f64 = 8.0;
/// It goes only where its arm reaches with so much of it to spare, and once there stays till it is
/// out of reach (of the arm; seen 2026-12-28: the hand held out into the air toward a bench too far).
const SPARE: f64 = 0.95;

/// Where the left hand is with the work.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Resting {
    /// How far it has come (0 to 1), and where it lies when it has.
    came: f64,
    lies: Option<Frame64>,
    bent: Option<Bent>,
}

/// Least jerk: how far a hand is on its way a share `t` of the time in.
pub(super) fn led(t: f64) -> f64 {
    t * t * t * (10.0 - 15.0 * t + 6.0 * t * t)
}

impl State {
    /// The left arm `drawn` (its shoulder with `torso`) on its way to where it `rests` (a
    /// point, the surface's normal, the way its fingers point), lying there, or going back; the
    /// eyes leant in `leant` of the way.
    pub(super) fn rest_left(
        &mut self,
        drawn: &mut [Frame64],
        torso: &Frame64,
        (rests, leant): (Option<(DVec3, DVec3, DVec3)>, Option<f64>),
        (up, forward, dt): (DVec3, DVec3, f64),
    ) {
        // It hangs down from the shoulders that lean in. (Left hanging where the body stood
        // while the head came down past it, with nowhere for the hand to lie the eyes were in its
        // sleeve; seen 2026-12-25 at the end of a board.)
        let share = leant.map_or(0.0, |_| led(self.working.came));
        let torso = &Frame64::new(
            drawn[1].position.lerp(torso.position, share),
            drawn[1].rotation.slerp(torso.rotation, share).normalize(),
        );
        if leant.is_some() {
            let shoulder = bones::joints()[SHOULDER[LEFT]].2;
            let gone = torso.transform_point(shoulder) - drawn[1].transform_point(shoulder);
            for k in ARM {
                drawn[k].position += gone;
            }
        }
        let r = &mut self.working.resting;
        let shoulder = torso.transform_point(bones::joints()[SHOULDER[LEFT]].2);
        let spare = if r.came > 0.0 { 1.0 } else { SPARE };
        let far = spare * arm_reach(LEFT, self.hands[LEFT].rest(Hold::Open));
        let lies = rests
            .map(|(at, normal, fingers)| self.hands[LEFT].flat_on(at, normal, fingers))
            .filter(|lies| lies.position.distance(shoulder) < far);
        let comes = lies.is_some() && leant.is_none_or(|share| share > LEANT);
        r.came = (r.came + if comes { dt / COMES } else { -dt / LEAVES }).clamp(0.0, 1.0);
        if let Some(to) = lies {
            let share = (SLIDES * dt).min(1.0);
            let from = r.lies.filter(|_| r.came > 0.0).unwrap_or(to);
            r.lies = Some(Frame64::new(
                from.position.lerp(to.position, share),
                from.rotation.slerp(to.rotation, share).normalize(),
            ));
        }
        let Some(lies) = r.lies.filter(|_| r.came > 0.0) else {
            r.bent = None;
            return;
        };
        let rest = self.hands[LEFT].rest(Hold::Open);
        let hangs = drawn[HAND] * rest;
        let gone = led(r.came);
        let past = lies.position + up * PAST.x + up.cross(forward) * PAST.y - forward * PAST.z;
        let (a, b) = (
            hangs.position.lerp(past, gone),
            past.lerp(lies.position, gone),
        );
        let held = Frame64::new(
            a.lerp(b, gone),
            hangs.rotation.slerp(lies.rotation, gone).normalize(),
        );
        let at = Reached {
            side: LEFT,
            torso,
            rest,
            held,
            up,
            forward,
        };
        let arm = at.arm(r.bent, dt);
        r.bent = Some(arm.at);
        // (Between the two it hangs from the same shoulder.)
        let stands = std::mem::replace(&mut drawn[1], *torso);
        blend_arm(drawn, LEFT, &arm.bones, led((r.came / TAKES).min(1.0)));
        drawn[1] = stands;
        if leant.is_some() {
            within_range(drawn, LEFT, rest);
        }
        if r.came > 0.5 {
            self.holds[LEFT] = Hold::Open;
        }
    }
}

#[cfg(test)]
#[path = "resting_tests.rs"]
mod tests;
