//! Stopping and standing still (G1.4a; G1.10): a stop finishes the step in hand and stands
//! where it set the feet (people stop in a little more than a step: Ridge et al. 2013), and a
//! person standing steps into place only when a foot is well off where it would stand (the body
//! turned on the spot, or pushed), once the body is at rest. (The user, 2026-10-23: it took
//! steps on the spot after stopping, the arms swinging with them.)

use super::facing::{STILL, signed_angle};
use super::feet::Foot;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// How far the pelvis may twist across a planted foot before that foot steps round (rad):
/// three quarters of the hip's twist limit (the ragdoll's, joint 5).
fn pivot_most() -> f64 {
    0.75 * bones::joint_twist(5).map_or(0.6, |(lo, hi)| lo.abs().max(hi))
}

/// How far a foot set down turning on the spot points on past the way faced, towards the way
/// `left` to turn (rad, signed): as far as the hip twists, so the pelvis comes on over it and
/// past it before it must step again (people turn half round in three to five steps, the foot
/// set down turned into the turn: Huxham et al. 2008). Not walking.
pub(super) fn leading(left: f64, in_place: bool) -> f64 {
    if in_place {
        left.clamp(-LEAD * pivot_most(), LEAD * pivot_most())
    } else {
        0.0
    }
}

/// (Within where a foot across the way faced steps again, [`strayed`].)
const LEAD: f64 = 0.8;

/// The body's velocity along the ground and how fast it gathers it (m/s²), followed closely:
/// where it will come to rest is planned by them. (By the body's motion as its lean follows it,
/// 0.2 s late, the last steps were set down past where it stopped, and one more was taken.)
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slowing {
    along: DVec3,
    ahead: f64,
}

/// How closely the slowing is followed (1/s): over two ticks.
const CLOSELY: f64 = 30.0;

impl Slowing {
    /// Seen going `along` over the last `span` (s).
    pub fn seen(&mut self, along: DVec3, span: f64) {
        let follow = (CLOSELY * span).min(1.0);
        let before = self.along;
        self.along += (along - before) * follow;
        let gathers = (self.along.length() - before.length()) / span;
        self.ahead += (gathers - self.ahead) * follow;
    }

    /// How far on and how long from now it comes to rest, braking by more than `braking`.
    pub fn halt(&self, braking: f64) -> Option<(DVec3, f64)> {
        let speed = self.along.length();
        (self.ahead < -braking).then(|| {
            let t = speed / -self.ahead;
            (self.along * (0.5 * t), t)
        })
    }
}

/// The most a last step is hurried to be down as the body comes to rest.
const LAST: f64 = 1.8;

/// How much quicker the stride goes for a foot in the air landing in `to_land` (s) to be down
/// when the body, `rest` from now, comes to rest.
pub(super) fn in_time(to_land: f64, rest: f64) -> f64 {
    (to_land / rest.max(1e-3)).clamp(1.0, LAST)
}

/// Feet one before the other are a way to stand (m).
const STAGGER: f64 = 0.30;
/// The farthest from under the hip a foot waits for the body to come to rest (m): a step at a
/// walk, half of it.
pub(super) const WAITS: f64 = 0.55;
/// Gathering speed at this (m/s²) it goes on after all.
const GOES_ON: f64 = 0.3;

/// Whether foot `f`, down, is where it will stand (`spot` now) once the body has gone `halt` on
/// and is at rest: it is not lifted again.
pub(super) fn stays(f: &Foot, spot: DVec3, halt: Option<DVec3>) -> bool {
    f.down && halt.is_some_and(|on| (f.plant - spot - on).length() < STAGGER)
}

/// Whether the body comes to rest over its feet as they stand (`was`: it already did): both
/// down, near where they would stand (`spots` now) once it has gone `halt` on.
pub(super) fn halted(
    feet: &[Foot; 2],
    spots: &[DVec3; 2],
    halt: Option<DVec3>,
    was: bool,
    (ahead, moves): (f64, bool),
) -> bool {
    let within = |on: DVec3, most: f64| {
        (feet.iter().zip(spots)).all(|(f, s)| (f.plant - *s - on).length() < most)
    };
    if !moves || !feet.iter().all(|f| f.down) || !within(DVec3::ZERO, WAITS) {
        return false;
    }
    if was {
        return ahead < GOES_ON;
    }
    halt.is_some_and(|on| within(on, STAGGER))
}

/// `heading` turned no further across any planted foot than [`pivot_most`]: the pelvis waits
/// at that twist for the foot to step round (hurried in `stand.rs` when stepping in place),
/// instead of turning on past it and dragging the planted sole's leg out past its reach —
/// standing, and in a walking turn (where the head and trunk lead while it waits).
pub(super) fn within_pivot(feet: &[Foot; 2], heading: DVec3, up: DVec3) -> DVec3 {
    let most = pivot_most();
    let mut heading = heading;
    for _ in 0..2 {
        for f in feet {
            if f.down {
                let across = signed_angle(up, f.facing, heading, 0.0);
                if across.abs() > most {
                    let back = across - most.copysign(across);
                    heading = (DQuat::from_axis_angle(up, -back) * heading).normalize();
                }
            }
        }
    }
    heading
}

/// A foot this far from where it would stand still steps there (m): about half a boot's
/// length, an offset that shows; nearer, the person stands as the feet came to rest.
pub(super) const SETTLE: f64 = 0.12;
/// Stood still, a foot steps into place only this far off where it would stand (m).
const STRAY: f64 = 0.32;
/// Slower than this (m/s) the body has come to rest after a stop: its last drift is no reason
/// to step.
const AT_REST: f64 = 0.03;

/// Whether a foot stands where it would stand still (`rest`: the ground's point and normal).
fn placed((f, (g, _)): (&Foot, &(DVec3, DVec3))) -> bool {
    (f.plant - *g).length() < SETTLE
}

/// Whether the feet stand where they would stand still, both down.
pub(super) fn settled(feet: &[Foot; 2], rest: &[(DVec3, DVec3); 2]) -> bool {
    feet.iter().all(|f| f.down) && feet.iter().zip(rest).all(placed)
}

/// Whether a foot, the body at rest at `speed` (m/s) facing `forward` (upright along `up`), is
/// so far off (or not down, or pointing too far across the way faced) that it steps. The
/// pointing: turning on the spot, the pelvis twists over a planted foot until the hip's twist
/// (the ragdoll's, joint 5) is near its limit; past three quarters of it the foot steps round
/// to face the way faced, as people pivot in steps of about 30° (Huxham et al. 2008: a 180°
/// turn takes three to five steps). Before, feet only stepped when the spot under the hip had
/// moved 15 cm, by which the planted soles had twisted some 70° in place.
pub(super) fn strayed(
    feet: &[Foot; 2],
    rest: &[(DVec3, DVec3); 2],
    speed: f64,
    forward: DVec3,
    up: DVec3,
) -> bool {
    // A tenth inside the clamp ([`within_pivot`] holds the pelvis at `pivot_most`): the foot
    // steps round before the pelvis is held, not only once it is.
    let across =
        |f: &Foot| f.down && signed_angle(up, f.facing, forward, 0.0).abs() > 0.9 * pivot_most();
    // (Turning with a heavy load, the body sways faster than it drifts after a stop.)
    (speed < STILL && feet.iter().any(across))
        || speed < AT_REST
            && (feet.iter().zip(rest)).any(|(f, (g, _))| !f.down || (f.plant - *g).length() > STRAY)
}

/// How far foot `f` is off how it would stand (`rest`, the body facing `forward`): 1 where it has
/// [`strayed`], by its place or by how it points. (By its place alone, turning on the spot the foot
/// that pointed right stepped again and again, and the hips waited for the other.)
pub(super) fn astray(f: &Foot, rest: DVec3, forward: DVec3, up: DVec3) -> f64 {
    let across = signed_angle(up, f.facing, forward, 0.0).abs() / (0.9 * pivot_most());
    ((f.plant - rest).length() / STRAY).max(across)
}

/// Stopping: notes each foot that has been in the air since the stop began (`up`).
pub(super) fn track(up: &mut [bool; 2], feet: &[Foot; 2]) {
    for (up, f) in up.iter_mut().zip(feet) {
        *up |= !f.down;
    }
}

/// Whether a stop is over: both feet down, and a foot in the air since it began has landed (the
/// step in hand finished) with neither left far off (else the other closes up in the same stop,
/// as people take a little more than a step: standing a frame between, it flickered), or both
/// already stand in place, or where they stay ([`stays`]: neither is lifted again. It waited for a
/// landing that never came, and they stood with their hips held by their feet, 45° off the way they
/// looked).
pub(super) fn over(feet: &[Foot; 2], rest: &[(DVec3, DVec3); 2], up: [bool; 2]) -> bool {
    let landed = (0..2).any(|s| feet[s].down && up[s]);
    let near = (feet.iter().zip(rest)).all(|(f, (g, _))| (f.plant - *g).length() <= STRAY);
    let stay = (feet.iter().zip(rest)).all(|(f, (g, _))| stays(f, *g, Some(DVec3::ZERO)));
    feet.iter().all(|f| f.down) && ((landed && near) || stay || settled(feet, rest))
}

#[cfg(test)]
#[path = "stop_tests.rs"]
mod stop_tests;

#[cfg(test)]
mod tests {
    use super::super::facing::signed_angle;
    use super::*;
    use creeer_math::det;

    #[test]
    fn a_stop_is_over_once_neither_foot_is_lifted_again() {
        let up = DVec3::Y;
        let foot = |z: f64| Foot::planted(DVec3::new(0.1, 0.0, z), up, DVec3::Z);
        let rest = [(DVec3::new(0.1, 0.0, 0.0), up); 2];
        // One foot 20 cm behind the other, neither lifted since the stop began: they stand so.
        assert!(over(&[foot(0.0), foot(-0.2)], &rest, [false; 2]));
        // Farther, that one still closes up.
        assert!(!over(&[foot(0.0), foot(-0.4)], &rest, [false; 2]));
    }

    #[test]
    fn turning_on_the_spot_the_foot_that_points_wrong_steps() {
        let (up, at) = (DVec3::Y, DVec3::new(0.1, 0.0, 0.0));
        let (s, c) = det::sin_cos(30.0f64.to_radians());
        let twisted = Foot::planted(at, up, DVec3::new(s, 0.0, c));
        let aside = Foot::planted(at + DVec3::X * 0.1, up, DVec3::Z);
        assert!(astray(&twisted, at, DVec3::Z, up) > astray(&aside, at, DVec3::Z, up));
    }

    #[test]
    fn a_planted_foot_steps_round_before_the_hip_twists_out() {
        let up = DVec3::Y;
        let foot = |deg: f64| {
            let (s, c) = det::sin_cos(deg.to_radians());
            Foot::planted(DVec3::new(0.1, 0.0, 0.0), up, DVec3::new(s, 0.0, c))
        };
        let rest = [(DVec3::new(0.1, 0.0, 0.0), up); 2];
        let feet = [foot(0.0), foot(0.0)];
        // Square: no step. Turned 20°: within the hip's twist (0.6 rad), no step. 40°: past
        // three quarters of it (34°), the foot steps round.
        assert!(!strayed(&feet, &rest, 0.0, DVec3::Z, up));
        let (s, c) = det::sin_cos(20.0f64.to_radians());
        assert!(!strayed(&feet, &rest, 0.0, DVec3::new(s, 0.0, c), up));
        let (s, c) = det::sin_cos(40.0f64.to_radians());
        assert!(strayed(&feet, &rest, 0.0, DVec3::new(s, 0.0, c), up));
        // Walking, a foot across the way faced is mid-stride, not strayed.
        assert!(!strayed(&feet, &rest, 1.0, DVec3::new(s, 0.0, c), up));
        assert!((signed_angle(up, DVec3::Z, DVec3::Z, 0.0)).abs() < 1e-12);
    }
}
