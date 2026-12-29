//! The curve a correction is eased out along, when snapshots resume past where the playback
//! clock had run on (see [`super::Playback`]).

use super::{Pose, smootherstep};
use creeer_math::glam::{DQuat, DVec3};

/// A correction being blended away, anchored at tick [`Blend::at`]: there the drawn
/// body was [`Blend::offset`] past the interpolated one, moving [`Blend::vel`] (m a
/// tick) differently and accelerating [`Blend::accel`] (m a tick²) differently, and
/// turned by [`Blend::turn`] from it. The position correction follows quintic Hermite
/// curves through those values to nothing, the offset over [`Blend::span`], the
/// velocity and the acceleration over [`Blend::quick`], so the drawn body meets the
/// resumed interpolation with its velocity and acceleration intact: no step in any of them, at either
/// end. The turn follows the smootherstep down over the same span.
#[derive(Clone, Copy, Debug)]
pub(super) struct Blend {
    pub(super) offset: DVec3,
    pub(super) vel: DVec3,
    pub(super) accel: DVec3,
    pub(super) turn: DQuat,
    pub(super) at: f64,
    /// Span of the blend (ticks): at least [`BLEND_TICKS`], longer for a larger
    /// correction (see `Playback::blend_span`), so no correction pops.
    pub(super) span: f64,
    /// Span its velocity is eased out over (ticks; the acceleration's is half of it).
    pub(super) quick: f64,
}

impl Blend {
    /// The quintic correction at `tick`, and its first two derivatives with respect
    /// to the tick (m and m a tick, m a tick²).
    pub(super) fn curve(&self, tick: f64) -> (DVec3, DVec3, DVec3) {
        // Quintic Hermite basis (value, slope, curvature at s = 0; all zero at s = 1), each
        // over its own span. The curvature basis ½s²(1−s)³ is the one whose second
        // derivative also vanishes at s = 1.
        let powers = |span: f64| {
            let s = ((tick - self.at) / span).clamp(0.0, 1.0);
            (s, s * s, s * s * s, s * s * s * s, s * s * s * s * s)
        };
        let t = self.span;
        let (s, s2, s3, s4, s5) = powers(t);
        let h0 = 1.0 - 10.0 * s3 + 15.0 * s4 - 6.0 * s5;
        let d0 = (-30.0 * s2 + 60.0 * s3 - 30.0 * s4) / t;
        let e0 = (-60.0 * s + 180.0 * s2 - 120.0 * s3) / (t * t);
        let t = self.quick;
        let (s, s2, s3, s4, s5) = powers(t);
        let h1 = (s - 6.0 * s3 + 8.0 * s4 - 3.0 * s5) * t;
        let d1 = 1.0 - 18.0 * s2 + 32.0 * s3 - 15.0 * s4;
        let e1 = (-36.0 * s + 96.0 * s2 - 60.0 * s3) / t;
        let t = 0.5 * self.quick;
        let (s, s2, s3, s4, s5) = powers(t);
        let h2 = 0.5 * (s2 - 3.0 * s3 + 3.0 * s4 - s5) * t * t;
        let d2 = 0.5 * (2.0 * s - 9.0 * s2 + 12.0 * s3 - 5.0 * s4) * t;
        let e2 = 1.0 - 9.0 * s + 18.0 * s2 - 10.0 * s3;
        (
            self.offset * h0 + self.vel * h1 + self.accel * h2,
            self.offset * d0 + self.vel * d1 + self.accel * d2,
            self.offset * e0 + self.vel * e1 + self.accel * e2,
        )
    }

    /// What is left of the turn at `tick` (1 at `at`, 0 once blended away).
    fn remaining_turn(&self, tick: f64) -> f64 {
        let s = ((tick - self.at) / self.span).clamp(0.0, 1.0);
        1.0 - smootherstep(s)
    }

    /// This blend's turn applied to `pose` at `tick` (its position curve is
    /// [`Blend::curve`]'s).
    pub(super) fn applied_turn(&self, mut pose: Pose, tick: f64) -> Pose {
        let left = self.remaining_turn(tick);
        if left > 0.0 {
            pose.orientation =
                (DQuat::IDENTITY.slerp(self.turn, left) * pose.orientation).normalize();
        }
        pose
    }
}

#[cfg(test)]
#[path = "easing_tests.rs"]
mod tests;
