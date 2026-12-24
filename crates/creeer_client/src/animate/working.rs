//! Hands at work with a blade (ADR-0129): the right on the handle where the work view has the
//! tool, the left flat on what it cuts, holding it down. The arms go there and back in a moment;
//! the tool is drawn where the blade is, the hand on it.

use super::arms::{Bent, Reached};
use super::hands::Hold;
use super::holding::blend_arm;
use super::{Animator, State};
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// How long the arms take to come to the work and to leave it (s).
const COMES: f64 = 0.25;

/// Where hands work: the right's grip on a handle of a radius (m; `Hands::grip`'s frame), and
/// where the left lies, if it finds a place: the point, the surface's normal and the way its
/// fingers point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub grip: Frame64,
    pub radius: f64,
    /// How far round the handle the hand has it, from the tool's own way (rad).
    pub round: f64,
    /// Whether the eyes are down close to it (then the arms alone are drawn).
    pub close: bool,
    pub rests: Option<(DVec3, DVec3, DVec3)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Working {
    /// What it works at (still told: on), as the arms go there and back.
    at: Option<Work>,
    on: bool,
    came: f64,
    /// How far the left hand has come to the wood, and where it is.
    rested: f64,
    left: Option<Frame64>,
    bent: [Option<Bent>; 2],
}

fn smooth(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

impl Animator {
    /// What character `key`'s hands work at this frame, if anything.
    pub fn works(&mut self, key: u32, work: Option<Work>) {
        if let Some(state) = self.states.get_mut(&key) {
            state.working.on = work.is_some();
            state.working.at = work.or(state.working.at);
        }
    }

    /// How far its arms have come to that work (0 to 1).
    pub fn at_work(&self, key: u32) -> f64 {
        (self.states.get(&key)).map_or(0.0, |s| smooth(s.working.came))
    }
}

impl State {
    pub(super) fn work_out(
        &mut self,
        mut bones: Vec<Frame64>,
        (up, forward): (DVec3, DVec3),
        dt: f64,
    ) -> Vec<Frame64> {
        let step = dt / COMES;
        let w = &mut self.working;
        w.came = (w.came + if w.on { step } else { -step }).clamp(0.0, 1.0);
        let Some(work) = w.at.filter(|_| w.came > 0.0) else {
            self.working = Working::default();
            return bones;
        };
        let torso = bones[1];
        let reach = |side: usize, rest: Frame64, held: Frame64, was: Option<Bent>| {
            Reached {
                side,
                torso: &torso,
                rest,
                held,
                up,
                forward,
            }
            .arm(was, dt)
        };
        let rest = self.hands[0].rest(Hold::Grip(work.radius));
        let held = work.grip * Frame64::new(DVec3::ZERO, DQuat::from_rotation_y(work.round));
        let arm = reach(0, rest, held, w.bent[0]);
        w.bent[0] = Some(arm.at);
        blend_arm(&mut bones, 0, &arm.bones, smooth(w.came));
        // The left, flat on the wood, sliding along with the work.
        let lies = work.rests.map(|(at, normal, fingers)| {
            let z = fingers.reject_from(normal).normalize_or(forward);
            let x = normal * -self.hands[1].palm_sign();
            let turn = DQuat::from_mat3(&DMat3::from_cols(x, z.cross(x), z));
            Frame64::new(at, turn)
        });
        let on = w.on && lies.is_some();
        w.rested = (w.rested + if on { step } else { -step }).clamp(0.0, 1.0);
        if let Some(to) = lies {
            let share = (8.0 * dt).min(1.0);
            w.left = Some(w.left.map_or(to, |from| {
                Frame64::new(
                    from.position.lerp(to.position, share),
                    from.rotation.slerp(to.rotation, share).normalize(),
                )
            }));
        }
        if let Some(left) = w.left.filter(|_| w.rested > 0.0) {
            let arm = reach(1, self.hands[1].rest(Hold::Open), left, w.bent[1]);
            w.bent[1] = Some(arm.at);
            blend_arm(&mut bones, 1, &arm.bones, smooth(w.rested));
            if w.rested > 0.5 {
                self.holds[1] = Hold::Open;
            }
        }
        bones
    }
}
