//! Stopping and standing still (G1.4a; G1.10): a stop finishes the step in hand and stands
//! where it set the feet (people stop in a little more than a step: Ridge et al. 2013), and a
//! person standing steps into place only when a foot is well off where it would stand (the body
//! turned on the spot, or pushed), once the body is at rest. (The user, 2026-10-23: it took
//! steps on the spot after stopping, the arms swinging with them.)

use super::facing::signed_angle;
use super::feet::Foot;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// How far the pelvis may twist across a planted foot before that foot steps round (rad):
/// three quarters of the hip's twist limit (the ragdoll's, joint 5).
fn pivot_most() -> f64 {
    0.75 * bones::joint_twist(5).map_or(0.6, |(lo, hi)| lo.abs().max(hi))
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
const STRAY: f64 = 0.15;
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
    let across = |f: &Foot| {
        f.down && signed_angle(up, f.facing, forward, 0.0).abs() > 0.9 * pivot_most()
    };
    speed < AT_REST
        && (feet.iter().zip(rest))
            .any(|(f, (g, _))| !f.down || (f.plant - *g).length() > STRAY || across(f))
}

#[cfg(test)]
mod tests {
    use super::super::facing::signed_angle;
    use super::*;
    use creeer_math::det;
    
    #[test]
    fn a_planted_foot_steps_round_before_the_hip_twists_out() {
        let up = DVec3::Y;
        let foot = |deg: f64| {
            let (s, c) = det::sin_cos(deg.to_radians());
            Foot::planted(
                DVec3::new(0.1, 0.0, 0.0),
                up,
                DVec3::new(s, 0.0, c),
            )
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

/// Stopping: notes each foot that has been in the air since the stop began (`up`).
pub(super) fn track(up: &mut [bool; 2], feet: &[Foot; 2]) {
    for (up, f) in up.iter_mut().zip(feet) {
        *up |= !f.down;
    }
}

/// Whether a stop is over: both feet down, and a foot in the air since it began has landed (the
/// step in hand finished) with neither left far off (else the other closes up in the same stop,
/// as people take a little more than a step: standing a frame between, it flickered), or both
/// already stand in place.
pub(super) fn over(feet: &[Foot; 2], rest: &[(DVec3, DVec3); 2], up: [bool; 2]) -> bool {
    let landed = (0..2).any(|s| feet[s].down && up[s]);
    let near = (feet.iter().zip(rest)).all(|(f, (g, _))| (f.plant - *g).length() <= STRAY);
    feet.iter().all(|f| f.down) && ((landed && near) || settled(feet, rest))
}
