//! The hands' plan of where they bring what they hold (ADR-0036; split from `hands.rs`):
//! - **Steered by the player (`directly`):** the one shared steered-carry step
//!   (`creeer_sim::carry::directly`, W3-13) — god-object tether, support blocking from the
//!   solver's own `World::supports(b)` (zero extra collision queries), smoothed weight
//!   transfer onto supports, torque-limited turn — adapted here only between the server's
//!   `Carry`/`Plan` and the shared plain-data step. The client steps the same function
//!   against its prediction world, so what is drawn is what the server's hands do.
//! - **Unsteered (`planned`):** critically damped within spare strength (G1 carry & play scenes).

use super::super::carry::{Carry, Plan};
use super::*;
use creeer_math::glam::DQuat;
use creeer_physics::world::Support;
use creeer_sim::carry;

/// How far the unsteered plan leads what is held at most (m), and its turn (rad).
const LEAD: f64 = 0.25;
const LEAD_TURN: f64 = 0.5;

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
    /// `still` (braced/fastening), and the hands' `(torque, inertia)`. The stepping itself is
    /// the shared `creeer_sim::carry::directly` the client predicts with.
    pub(super) fn directly(
        c: &mut Carry,
        (centre, v, up): (DVec3, DVec3, DVec3),
        (target_world, target_turn): (DVec3, DQuat),
        (held_world, held_turn): (DVec3, DQuat),
        supports: &[Support],
        still: bool,
        (torque, inertia): (f64, f64),
    ) -> SteeredStep {
        let supports: Vec<carry::SupportHit> = supports
            .iter()
            .map(|s| carry::SupportHit {
                normal: s.normal,
                force: s.force,
                fixed: s.other.is_none(),
                gap: 0.0,
            })
            .collect();
        let out = carry::directly(
            carry::SteeredPlan {
                at: c.plan.at,
                turn: c.plan.turn,
                rest_share: c.rest_share,
            },
            (centre, v, up),
            (target_world, target_turn),
            (held_world, held_turn),
            &supports,
            still,
            carry::steered_alpha(torque, inertia),
            c.one_hand,
            DT,
        );
        c.plan = Plan {
            at: out.plan.at,
            velocity: out.world_velocity - v,
            turn: out.plan.turn,
            spin: out.spin,
            there: true,
        };
        c.rest_share = out.plan.rest_share;
        SteeredStep {
            rest_share: c.rest_share,
            world_velocity: out.world_velocity,
        }
    }

    /// Carrier `c`'s plan while what they hold is held still in the world, they going `v` (m/s): it
    /// goes back past them as fast. (Planned towards there from rest beside them, it went along with
    /// them at first: what was taken on the walk slid 6 cm before it was led away; ADR-0169.)
    pub(super) fn stands(c: &mut Carry, (at, turn): (DVec3, DQuat), v: DVec3) -> DVec3 {
        (c.plan.at, c.plan.velocity) = (at, -v);
        (c.plan.turn, c.plan.spin) = (turn, DVec3::ZERO);
        DVec3::ZERO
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
