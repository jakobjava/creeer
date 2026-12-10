//! The one steered-carry step (W3-13, ARCHITECTURE §2 "One carry"): the god-object plan the
//! server's hands follow and the client steps to draw its own load a round trip early, so the
//! drawn load is never a law the server does not follow.
//!
//! The plan leads the point held by at most the tether ([`super::STEERED_LEAD`]*), so pressing
//! a load onto a surface cannot wind the grip spring up (releasing would pop or launch it);
//! movement into a support is blocked where the load actually touches (the server's last-step
//! contact supports, on the client the predicted world's touches there); the load's weight
//! transfers smoothly onto a downward support as the aim presses it down, and comes straight
//! back to the hands on lift-off; turning is the one torque-limited stopping curve of
//! [`super::steered_turn_step_with`], tethered the same way. This is Zilles and Salisbury's
//! (1995) god-object proxy: the hand's intent (the aim) kept apart from what the world lets
//! the load do, the difference held in the tether instead of drawn through the obstacle.
//!
//! Pure stepping on plain data — the caller's plan in, the next plan out — so the server
//! (`creeer_server`'s `hands_plan`, over its physics supports) and the client (`steered`,
//! over its prediction world's touches) run literally the same code.

use super::{steered_move_step_with, steered_turn_step_with};
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::so3;

/// Gentle lateral press into fixed vertical surfaces (tree trunk, hole wall) so parts stay flush
/// without shoving the player backwards (m).
const SIDE_SEAT: f64 = 0.002;
/// How far below a seated support the player aims before full weight transfers to the support (m).
const WEIGHT_RAMP: f64 = 0.06;

/// The hands' steered plan, in the world's axes: where they bring the grip point, as an offset
/// from the avatar's centre (`at`, m), how the load is turned, and the smoothed share of its
/// weight the supports carry (0 in the air, 1 resting).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteeredPlan {
    pub at: DVec3,
    pub turn: DQuat,
    pub rest_share: f64,
}

/// What holds the load up or back this step, as the law needs it: the contact normal (unit,
/// towards the load), its force (N; the server's measured contact force, on the client the
/// contact's existence while pressing), whether what it touches is fixed (ground, fixed
/// geometry) rather than a movable body, and the gap there (m; negative where they overlap —
/// the server's contacts are in contact, 0; the client's touches report the real gap, for
/// the client's proxy push-out).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SupportHit {
    pub normal: DVec3,
    pub force: f64,
    pub fixed: bool,
    pub gap: f64,
}

/// One step's result: the next plan, the grip's true world velocity (m/s, for the grip damper),
/// and the load's planned spin (rad/s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteeredOut {
    pub plan: SteeredPlan,
    pub world_velocity: DVec3,
    pub spin: DVec3,
}

/// The torque the hands turn a steered load with (N·m): one wrist's ([`super::WRIST`]), or both
/// hands' at the grip's span for a load of bounding `radius` (m).
pub fn steered_torque(one_hand: bool, radius: f64) -> f64 {
    if one_hand {
        super::WRIST
    } else {
        super::two_hand_torque(2.0 * radius)
    }
}

/// The steered turn's angular acceleration limit (rad/s²): three quarters of the hands' torque
/// over the load's largest moment of inertia (kg·m²), at least 4 rad/s² so a heavy load still
/// turns. The moment is the shape's own tensor diagonal's largest (the server's body shape,
/// on the client the replicated shape's).
pub fn steered_alpha(torque: f64, largest_moment: f64) -> f64 {
    (0.75 * torque / largest_moment.max(1e-6)).max(4.0)
}

/// One steered step of `dt` s: the plan `plan` towards the aim `(target_world, target_turn)`,
/// given where the grip point actually is (`held_world`, `held_turn`), the avatar's
/// `(centre, v, up)`, what supports the load (`supports`), whether the hold is `still`
/// (braced/fastening: the supports do not block and the velocity is nothing), the turn's
/// acceleration limit `alpha` (rad/s²) and the one-hand/two-hand speed caps.
#[allow(clippy::too_many_arguments)]
pub fn directly(
    plan: SteeredPlan,
    (centre, v, up): (DVec3, DVec3, DVec3),
    (target_world, target_turn): (DVec3, DQuat),
    (held_world, held_turn): (DVec3, DQuat),
    supports: &[SupportHit],
    still: bool,
    alpha: f64,
    one_hand: bool,
    dt: f64,
) -> SteeredOut {
    let prev_world = centre - v * dt + plan.at;
    let (lead_cap, lead_turn_cap, fastest, brake, max_turn) = if one_hand {
        (
            super::STEERED_LEAD_LIGHT,
            super::STEERED_LEAD_TURN_LIGHT,
            super::LIGHT_FASTEST,
            super::LIGHT_BRAKE,
            super::LIGHT_TURN,
        )
    } else {
        (
            super::STEERED_LEAD,
            super::STEERED_LEAD_TURN,
            super::STEERED_FASTEST,
            super::STEERED_BRAKE,
            super::STEERED_TURN,
        )
    };
    let mut rest_share = plan.rest_share;
    // 1. Tether the current plan position to the actual physical grip (god-object rule).
    let mut cur_world = centre + plan.at;
    let lag = cur_world - held_world;
    if lag.length() > lead_cap {
        cur_world = held_world + lag * (lead_cap / lag.length());
    }
    // 2. Advance towards target with smooth human ease-out (prevents slamming boards into
    //    nailed stringers at 2 m/s), yielding against downward supports and fixed walls.
    let mut next_world = steered_move_step_with(cur_world, target_world, dt, fastest, brake);
    let mut want_rest: f64 = 0.0;
    let mut blocked_normals: Vec<DVec3> = Vec::new();
    let lifting_up = (target_world - held_world).dot(up) > 0.015;
    if !still {
        for s in supports.iter().filter(|s| s.force > 0.5) {
            let n = s.normal.normalize_or_zero();
            if n == DVec3::ZERO {
                continue;
            }
            let supporting_up = n.dot(up) > 0.5;
            let fixed_side = s.fixed && n.dot(up).abs() <= 0.5;
            // Never hinder lifting upward against movable parts on top, and never stick to
            // loose movable parts brushed sideways.
            if !supporting_up && !fixed_side {
                continue;
            }
            let aim_into = (held_world - target_world).dot(n);
            if supporting_up && aim_into > -0.005 {
                let press = ((aim_into + 0.005) / WEIGHT_RAMP).clamp(0.0, 1.0);
                want_rest = want_rest.max(press);
            }
            if aim_into > 0.0 {
                let seat = if supporting_up { 0.0 } else { SIDE_SEAT };
                let pen = (held_world - next_world).dot(n);
                if pen > seat {
                    next_world += n * (pen - seat);
                    blocked_normals.push(n);
                }
            }
        }
    }
    // Smooth weight transfer: drops immediately when lifting up, ramps smoothly when setting
    // down, and holds briefly across 1-tick contact micro-flickers so there is zero chatter.
    if still || lifting_up {
        rest_share = 0.0;
    } else if want_rest > rest_share {
        rest_share += (want_rest - rest_share) * 0.35;
    } else {
        rest_share = (rest_share * 0.80).max(want_rest);
        if rest_share < 0.01 {
            rest_share = 0.0;
        }
    }
    // While resting downward on a support, keep gentle downward speed even during 1-tick
    // support micro-gaps so the part never slams back down at 2 m/s.
    if rest_share > 0.1 && !lifting_up {
        let down = (held_world - next_world).dot(up);
        if down > 0.0 {
            let cap = (0.005 * (1.0 - rest_share)).max(0.0);
            if down > cap {
                next_world += up * (down - cap);
                blocked_normals.push(up);
            }
        }
    }
    let post_lag = next_world - held_world;
    if post_lag.length() > lead_cap {
        next_world = held_world + post_lag * (lead_cap / post_lag.length());
    }
    let mut world_velocity = if still {
        DVec3::ZERO
    } else {
        ((next_world - prev_world) / dt).clamp_length_max(v.length() + fastest)
    };
    for n in &blocked_normals {
        let into = world_velocity.dot(*n);
        if into < 0.0 {
            world_velocity -= *n * into;
        }
    }
    // 3. Unified torque-limited rotation for every orientation (lying, standing, rolled).
    let (mut planned_turn, mut spin) =
        steered_turn_step_with(plan.turn, target_turn, alpha, max_turn, dt);
    let lead = so3::log(planned_turn * held_turn.conjugate());
    if lead.length() > lead_turn_cap {
        let way = lead / lead.length();
        planned_turn = (so3::exp(way * lead_turn_cap) * held_turn).normalize();
        spin -= way * spin.dot(way).max(0.0);
    }
    SteeredOut {
        plan: SteeredPlan {
            at: next_world - centre,
            turn: planned_turn,
            rest_share,
        },
        world_velocity,
        spin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_math::glam::DVec3;

    const DT: f64 = 1.0 / 60.0;
    fn plan_at(at: DVec3) -> SteeredPlan {
        SteeredPlan {
            at,
            turn: DQuat::IDENTITY,
            rest_share: 0.0,
        }
    }

    #[test]
    fn free_space_moves_at_the_braking_profile_within_the_tether() {
        let held = DVec3::new(0.0, 1.0, 0.0);
        // 30 cm ahead: the braking profile's step, sqrt(2·brake·dist)·dt.
        let out = directly(
            plan_at(held),
            (DVec3::ZERO, DVec3::ZERO, DVec3::Y),
            (held + DVec3::X * 0.3, DQuat::IDENTITY),
            (held, DQuat::IDENTITY),
            &[],
            false,
            60.0,
            false,
            DT,
        );
        let step = (2.0 * super::super::STEERED_BRAKE * 0.3).sqrt() * DT;
        assert!((out.plan.at.x - step).abs() < 1e-9, "{out:?} vs {step}");
        assert!((out.plan.at - held).length() <= super::super::STEERED_LEAD + 1e-12);
        // A plan already led past the tether is pulled back to it before it advances.
        let out = directly(
            plan_at(held + DVec3::X * 0.5),
            (DVec3::ZERO, DVec3::ZERO, DVec3::Y),
            (held + DVec3::X * 2.0, DQuat::IDENTITY),
            (held, DQuat::IDENTITY),
            &[],
            false,
            60.0,
            false,
            DT,
        );
        assert!(
            (out.plan.at - held).length() <= super::super::STEERED_LEAD + 1e-12,
            "{out:?}"
        );
    }

    #[test]
    fn a_fixed_side_wall_stops_the_plan_and_kills_the_velocity_into_it() {
        // Aimed 20 cm east into a fixed wall whose normal (towards the load) points west:
        // the plan stops at the held surface (2 mm seat) and carries no velocity into it.
        let held = DVec3::new(0.0, 1.0, 0.0);
        let wall = SupportHit {
            normal: -DVec3::X,
            force: 10.0,
            fixed: true,
            gap: 0.0,
        };
        let out = directly(
            plan_at(held),
            (DVec3::ZERO, DVec3::ZERO, DVec3::Y),
            (held + DVec3::X * 0.2, DQuat::IDENTITY),
            (held, DQuat::IDENTITY),
            &[wall],
            false,
            60.0,
            false,
            DT,
        );
        assert!(out.plan.at.x <= held.x + 0.002 + 1e-12, "{out:?}");
        assert!(out.world_velocity.x.abs() < 1e-12, "{out:?}");
    }

    #[test]
    fn weight_ramps_onto_a_downward_support_and_drops_on_lift_off() {
        let held = DVec3::new(0.0, 1.0, 0.0);
        let ground = SupportHit {
            normal: DVec3::Y,
            force: 100.0,
            fixed: true,
            gap: 0.0,
        };
        // Aiming 10 cm below the held point onto the ground: full press, share ramps 35% a tick.
        let down = directly(
            plan_at(held),
            (DVec3::ZERO, DVec3::ZERO, DVec3::Y),
            (held - DVec3::Y * 0.1, DQuat::IDENTITY),
            (held, DQuat::IDENTITY),
            &[ground],
            false,
            60.0,
            false,
            DT,
        );
        assert!((down.plan.rest_share - 0.35).abs() < 1e-12, "{down:?}");
        // The plan itself does not sink below the held point (the support holds it).
        assert!(down.plan.at.y >= held.y - 1e-12, "{down:?}");
        // Lifting the aim back above drops the share at once.
        let up = directly(
            down.plan,
            (DVec3::ZERO, DVec3::ZERO, DVec3::Y),
            (held + DVec3::Y * 0.1, DQuat::IDENTITY),
            (held, DQuat::IDENTITY),
            &[ground],
            false,
            60.0,
            false,
            DT,
        );
        assert_eq!(up.plan.rest_share, 0.0, "{up:?}");
    }

    #[test]
    fn the_turn_is_tethered_to_the_held_turn() {
        // A long step towards a quarter turn: the planned turn leads the held turn by the cap.
        let held = DVec3::new(0.0, 1.0, 0.0);
        let out = directly(
            plan_at(held),
            (DVec3::ZERO, DVec3::ZERO, DVec3::Y),
            (
                held,
                DQuat::from_axis_angle(DVec3::Y, std::f64::consts::FRAC_PI_2),
            ),
            (held, DQuat::IDENTITY),
            &[],
            false,
            600.0,
            false,
            0.1,
        );
        let angle = out.plan.turn.angle_between(DQuat::IDENTITY);
        assert!(
            (angle - super::super::STEERED_LEAD_TURN).abs() < 1e-6,
            "{angle} rad"
        );
    }
}
