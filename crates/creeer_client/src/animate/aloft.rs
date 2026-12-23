//! In the air and in the water (G1.3g; split from `stand.rs`): the pose of a body whose feet
//! have nothing to stand on.

use super::facing::{self, STILL};
use super::pose::{Ankles, Mode, free};
use super::{State, upper};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::JUMP_SPEED;

/// Further below the feet than this, the ground is not stood on (m): in the air, or on
/// something unknown as ground (a crate): the feet stand at the body's height.
pub(super) const REACH: f64 = 0.3;
/// Water this deep at the body's centre and it treads water (m).
const SWIMS: f64 = 0.4;
/// Rising faster than this it has jumped (m/s): half a jump's speed.
pub(super) const TAKE_OFF: f64 = 0.5 * JUMP_SPEED;
/// The feet's level this far above the ground has left it (m).
const LIFT_OFF: f64 = 0.03;
/// Gathering speed downward faster than this, it falls freely (m/s²): half of gravity.
const FREE_FALL: f64 = 0.5 * 9.806_65;
/// The ankles drawn up and forward at the top of a flight (m, in the body's frame).
const TUCK: DVec3 = DVec3::new(0.0, 0.12, 0.08);

impl State {
    /// The pose in the water or in the air, if it is in either (`root` and `turns` standing; the
    /// feet's `spots`, the ground within reach of a point by `ground_at`).
    pub(super) fn aloft(
        &mut self,
        (root, mut turns): (Frame64, [DQuat; 14]),
        spots: &[DVec3; 2],
        ground_at: &dyn Fn(DVec3) -> Option<(DVec3, DVec3)>,
        (up, forward, speed, dt): (DVec3, DVec3, f64, f64),
        ground: &dyn super::feet::Ground,
    ) -> Option<(Mode, Frame64, [DQuat; 14], Ankles)> {
        let base = root;
        if ground.depth(self.centre) > SWIMS {
            self.feet = None;
            upper::treading(&mut turns, self.time);
            {
                let tw = self.twist;
                facing::turned(tw, &mut turns);
            }
            let ankles = free(
                root,
                |side, t| {
                    let s = creeer_math::det::sin(
                        std::f64::consts::TAU * 0.8 * t + std::f64::consts::PI * side,
                    );
                    DVec3::new(0.0, 0.3, 0.15 * s)
                },
                self.time,
                up,
                forward,
            );
            return Some((Mode::Swimming, root, turns, ankles));
        }
        // How far the feet's level is above the ground under the body.
        let clear = ground
            .under(base.position + up * 0.5, up)
            .filter(|(_, n)| n.dot(up) > 0.0)
            .map_or(f64::INFINITY, |(g, _)| (base.position - g).dot(up));
        let beyond = clear > REACH && spots.iter().all(|&s| ground_at(s).is_none());
        // In the air: moving with nothing within reach underfoot; or pushed off the ground
        // rising as a jump leaves it; and from either, as long as it falls freely below.
        let flying = (beyond && speed > STILL)
            || self.leapt
            || (self.climb > TAKE_OFF && clear > LIFT_OFF)
            || (self.mode == Mode::Airborne && clear > LIFT_OFF && self.sinking > FREE_FALL);
        if flying {
            if self.mode != Mode::Airborne {
                // Leaving the ground it falls freely from then on: the push that sent it up
                // is not a fall slowing (measured, the leap would read so for 0.2 s).
                self.sinking = 2.0 * FREE_FALL;
                self.flight = self.climb;
            }
            self.flight -= 2.0 * FREE_FALL * dt;
            self.feet = None;
            upper::airborne(&mut turns);
            {
                let tw = self.twist;
                facing::turned(tw, &mut turns);
            }
            // Legs drawn up at the top of a flight, down at leaving and meeting again.
            let rise = (self.flight / JUMP_SPEED).clamp(-1.0, 1.0);
            let tuck = (1.0 - rise * rise) * (1.0 - rise * rise);
            let ankles = free(root, |_, _| TUCK * tuck, self.time, up, forward);
            return Some((Mode::Airborne, root, turns, ankles));
        }
        None
    }
}
