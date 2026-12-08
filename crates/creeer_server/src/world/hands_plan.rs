//! The hands' plan of where they bring what they hold (ADR-0036; split from `hands.rs`):
//! - **Steered by the player (`directly`):** contact-compliant god-object controller using the
//!   solver's own `World::supports(b)` (zero extra collision queries!). Smoothly transfers weight
//!   onto supporting surfaces when lowered, stops inward spring wind-up and bounce, cushions
//!   rotations against ground contacts, and turns with a unified torque-limited stopping curve.
//! - **Unsteered (`planned`):** critically damped within spare strength (G1 carry & play scenes).

use super::super::carry::{Carry, Plan};
use super::*;
use creeer_math::glam::DQuat;
use creeer_physics::world::Support;
use creeer_sim::carry;

/// How far the unsteered plan leads what is held at most (m), and its turn (rad).
const LEAD: f64 = 0.25;
const LEAD_TURN: f64 = 0.5;
/// Tight god-object tether while steered (m, rad): prevents spring wind-up against obstacles so
/// releasing (`G`) never pops or launches a resting part, and keeps 8 Hz grip equilibrium speed
/// (`(w/2) * lead ≈ 3 rad/s`) matched to `carry::STEERED_TURN` so heavy poles never overshoot.
const DIRECT_LEAD: f64 = 0.08;
const DIRECT_LEAD_TURN: f64 = 0.12;
/// Wider tether for light one-handed items so crisp wrist turns are never throttled by lag.
const DIRECT_LEAD_LIGHT: f64 = 0.20;
const DIRECT_LEAD_TURN_LIGHT: f64 = 0.35;
/// Gentle lateral press into fixed vertical surfaces (tree trunk, hole wall) so parts stay flush
/// without shoving the player backwards (m).
const SIDE_SEAT: f64 = 0.002;
/// How far below a seated support the player aims before full weight transfers to the support (m).
const WEIGHT_RAMP: f64 = 0.06;

/// Result of one contact-compliant steered step: smoothed weight-transfer share (0 = in air,
/// 1 = resting weight on supports) and true world-space target velocity for the grip damper.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SteeredStep {
    pub(super) rest_share: f64,
    pub(super) world_velocity: DVec3,
}

impl ServerWorld {
    /// Carrier `c`'s steered plan one step towards `(target_world, target_turn)`, given where the
    /// held point actually is (`held_world`, `held_turn`), the avatar's `(centre, v, up)`, active
    /// `supports` from the last physics step (zero extra collision cost), whether the hold is
    /// `still` (braced/fastening), and the hands' `(torque, inertia)`.
    pub(super) fn directly(
        c: &mut Carry,
        (centre, v, up): (DVec3, DVec3, DVec3),
        (target_world, target_turn): (DVec3, DQuat),
        (held_world, held_turn): (DVec3, DQuat),
        supports: &[Support],
        still: bool,
        (torque, inertia): (f64, f64),
    ) -> SteeredStep {
        let prev_world = centre - v * DT + c.plan.at;
        let (lead_cap, lead_turn_cap, fastest, brake, max_turn) = if c.one_hand {
            (
                DIRECT_LEAD_LIGHT,
                DIRECT_LEAD_TURN_LIGHT,
                carry::LIGHT_FASTEST,
                carry::LIGHT_BRAKE,
                carry::LIGHT_TURN,
            )
        } else {
            (
                DIRECT_LEAD,
                DIRECT_LEAD_TURN,
                carry::FASTEST,
                carry::STEERED_BRAKE,
                carry::STEERED_TURN,
            )
        };
        // 1. Tether current plan position to the actual physical grip (god-object rule).
        let mut cur_world = centre + c.plan.at;
        let lag = cur_world - held_world;
        if lag.length() > lead_cap {
            cur_world = held_world + lag * (lead_cap / lag.length());
        }
        // 2. Advance towards target with smooth human ease-out (prevents slamming boards into
        //    nailed stringers at 2 m/s), yielding against downward supports and fixed walls.
        let mut next_world =
            carry::steered_move_step_with(cur_world, target_world, DT, fastest, brake);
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
                let fixed_side = s.other.is_none() && n.dot(up).abs() <= 0.5;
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
            c.rest_share = 0.0;
        } else if want_rest > c.rest_share {
            c.rest_share += (want_rest - c.rest_share) * 0.35;
        } else {
            c.rest_share = (c.rest_share * 0.80).max(want_rest);
            if c.rest_share < 0.01 {
                c.rest_share = 0.0;
            }
        }
        // While resting downward on a support, keep gentle downward speed even during 1-tick
        // support micro-gaps so the part never slams back down at 2 m/s.
        if c.rest_share > 0.1 && !lifting_up {
            let down = (held_world - next_world).dot(up);
            if down > 0.0 {
                let cap = (0.005 * (1.0 - c.rest_share)).max(0.0);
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
            ((next_world - prev_world) / DT).clamp_length_max(v.length() + fastest)
        };
        for n in &blocked_normals {
            let into = world_velocity.dot(*n);
            if into < 0.0 {
                world_velocity -= *n * into;
            }
        }
        // 3. Unified torque-limited rotation for every orientation (lying, standing, rolled).
        let alpha = (0.75 * torque / inertia.max(1e-6)).max(4.0);
        let (mut planned_turn, mut spin) =
            carry::steered_turn_step_with(c.plan.turn, target_turn, alpha, max_turn, DT);
        let lead = creeer_physics::so3::log(planned_turn * held_turn.conjugate());
        if lead.length() > lead_turn_cap {
            let way = lead / lead.length();
            planned_turn = (creeer_physics::so3::exp(way * lead_turn_cap) * held_turn).normalize();
            spin -= way * spin.dot(way).max(0.0);
        }
        c.plan = Plan {
            at: next_world - centre,
            velocity: world_velocity - v,
            turn: planned_turn,
            spin,
            there: true,
        };
        SteeredStep {
            rest_share: c.rest_share,
            world_velocity,
        }
    }

    /// Carrier `c`'s unsteered plan one step on towards `(target, turn)`: critically damped, its
    /// acceleration within what its spare strength gives a load of `mass`, its speed and turn
    /// within the hands', and never more than [`LEAD`] ahead of the point `held` (where the
    /// load is held now). Returns the plan's acceleration.
    pub(super) fn planned(
        c: &mut Carry,
        (target, turn, held, held_turn): (DVec3, DQuat, DVec3, DQuat),
        mass: f64,
        (gravity, (torque, inertia)): (DVec3, (f64, f64)),
    ) -> DVec3 {
        let w = 2.0 * std::f64::consts::PI * carry::PLAN_HZ;
        let p = &mut c.plan;
        let spare = carry::plan_spare(mass, gravity.length(), c.one_hand);
        let mut a = (target - p.at) * (w * w) - p.velocity * (2.0 * w);
        a = a.clamp_length_max(spare);
        p.velocity = (p.velocity + a * DT).clamp_length_max(carry::FASTEST);
        p.at += p.velocity * DT;
        let ahead = p.at - held;
        if ahead.length() > LEAD {
            let way = ahead / ahead.length();
            p.at = held + way * LEAD;
            p.velocity -= way * p.velocity.dot(way).max(0.0);
        }
        let alpha_most = (0.5 * torque / inertia.max(1e-6)).max(0.5);
        let off = creeer_physics::so3::log(turn * p.turn.conjugate());
        let alpha = (off * (w * w) - p.spin * (2.0 * w)).clamp_length_max(alpha_most);
        p.spin = (p.spin + alpha * DT).clamp_length_max(carry::TURNING_AT_MOST);
        p.turn = (creeer_physics::so3::exp(p.spin * DT) * p.turn).normalize();
        let lead = creeer_physics::so3::log(p.turn * held_turn.conjugate());
        if lead.length() > LEAD_TURN {
            let way = lead / lead.length();
            p.turn = (creeer_physics::so3::exp(way * LEAD_TURN) * held_turn).normalize();
            p.spin -= way * p.spin.dot(way).max(0.0);
        }
        p.there = (target - p.at).length() < 0.03 && (p.at - held).length() < 0.05;
        a
    }
}
