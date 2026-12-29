//! A bit turned on a crank (`Command::Stroke` with one in hand, ADR-0157): its screw draws it in by
//! its own pitch each turn, as far as the hand's force round the crank pays for the wood what cuts
//! behind the screw takes out. Set on the wood it goes straight on the way it was set, and nowhere
//! else; the wood is turned with it as hard as it cuts, if nothing holds that.

use super::contact_work::{WorkLay, WorkRay};
use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::Stroke;
use creeer_sim::carry;
use creeer_sim::items::Item;
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

/// The least a hole goes deeper at once (m); what is left thinner than this breaks out with it.
const BITE: f64 = 0.8e-3;
/// How near where it was set, and how nearly the way, it is still the same hole (m; the cosine).
const SAME: f64 = 3e-3;
const STRAIGHT: f64 = 0.998;
/// Turned on without a stop (ticks) in loose wood it is the same one if it goes this nearly the same
/// way.
const IN_IT: u64 = 15;
const LEANT: f64 = 0.95;
/// How far behind the wood's face its other side is looked for (m).
const LOOKED: f64 = 0.45;
/// The body leans on the pad with so much (N).
const LEANS: f64 = 50.0;
/// The bit in it, the wood does not get away from there under so much (N).
const HOLDS: f64 = 200.0;
/// Turning with the bit faster than this it is not held (rad/s).
const SPINS: f64 = 1.5;

/// Where a bit went in (`piece`'s own frame; `held`, in the world, where the hands keep it), and how
/// far its screw's tip is in (m).
#[derive(Clone, Debug)]
pub(super) struct Bored {
    tool: Option<EntityId>,
    piece: EntityId,
    on: DVec3,
    into: DVec3,
    held: DVec3,
    fed: f64,
    tick: u64,
}

pub(super) type Bores = BTreeMap<EntityId, Bored>;

impl ServerWorld {
    /// Avatar `by` turns the crank in hand as `stroke` tells, its bit set on `body` and pressed
    /// `into` it.
    pub(super) fn bore(
        &mut self,
        by: EntityId,
        (body, stroke): (EntityId, &Stroke),
        locked: &LockedHead,
        into: DVec3,
    ) {
        let bit = match self.held_item(by) {
            Some(Item::Made(a)) => a.bit(),
            _ => None,
        };
        let at = stroke.target.at;
        let (Some(bit), Some((solid, piece, pos, turn, hit))) = (bit, self.aim_hit(body, at, into))
        else {
            return;
        };
        let Some(law) = self.workpiece_law_solid(&solid) else {
            return;
        };
        let own = turn.conjugate();
        let mut set = Bored {
            tool: locked.entity,
            piece,
            on: own * (at - pos),
            into: own * into,
            held: at,
            fed: 0.0,
            tick: self.tick,
        };
        let mut since = 1;
        if let Some(was) = self.bores.remove(&by).filter(|was| {
            // (Its screw in, it stays where it is, however far the wood is turned with it since the
            // player saw it.)
            let on = self.tick - was.tick < IN_IT && was.fed > BITE;
            let (same, straight) = if on && !self.held_still(piece) {
                (f64::INFINITY, LEANT)
            } else if on {
                (bit.radius, STRAIGHT)
            } else {
                (SAME, STRAIGHT)
            };
            was.tool == set.tool
                && was.piece == piece
                && (was.on - set.on).length() < same
                && was.into.dot(set.into) > straight
        }) {
            since = self.tick.saturating_sub(was.tick).clamp(1, 30);
            (set.on, set.into, set.fed) = (was.on, was.into, was.fed);
            set.held = was.held;
        } else {
            // (In a hole already it stands in its middle, and begins at the bottom of that.)
            if let Some(middle) = solid.hole_at(set.on, set.into, bit.radius) {
                set.on = middle;
                // (And goes on as straight as its floor is: a hair askew it nicked the walls.)
                if -hit.normal.dot(set.into) > STRAIGHT {
                    set.into = -hit.normal;
                }
            }
            set.fed = (hit.point - set.on).dot(set.into).max(0.0);
        }
        let Some(floor) = solid
            .raycast(set.on - set.into * SAME, set.into, 2.0 * LOOKED)
            .map(|h| (h.point - set.on).dot(set.into))
        else {
            // (Through, it turns in its hole and nothing goes with it.)
            self.bores.insert(by, set);
            return;
        };
        // (No faster than a hand goes, however much is told.)
        #[allow(clippy::cast_precision_loss)] // a few ticks
        let ticks = since as f64;
        let travel = (stroke.travel).clamp(0.0, carry::HAND_SPEED * DT * (ticks + 4.0));
        // What it takes to bore a metre: the hand has no more to give than its force on its way.
        let costs = PI * bit.radius * bit.radius * law.u_bore;
        // (So far it goes round in the wood: not as far as the wood goes round with it.)
        let time = ticks * DT;
        let spins = self.spins(piece, turn * set.into);
        let round = (travel / bit.throw - spins * time).max(0.0);
        let mut goes = round / TAU * bit.pitch;
        let cuts = set.fed + goes > bit.lead;
        if cuts {
            goes = goes.min(carry::CRANKED_FORCE * bit.throw * round / costs);
        }
        set.fed += goes;
        if cuts {
            let bit = (travel / bit.throw / time, costs * bit.pitch / TAU, time);
            if self.turns_with(piece, (pos + turn * set.on, set.held), turn * set.into, bit) {
                self.note(by, "It turns with the bit: hold it fast first".into());
            }
        }
        let left = solid
            .raycast(set.on + set.into * LOOKED, -set.into, LOOKED)
            .map_or(0.0, |h| (h.point - set.on).dot(set.into) - floor);
        let deeper = set.fed - bit.lead - floor;
        if deeper < BITE.min(left) || left <= 0.0 {
            self.bores.insert(by, set);
            return;
        }
        let deeper = if left - deeper < BITE {
            left + 1e-3
        } else {
            deeper
        };
        let mouth = pos + turn * set.on;
        let done = self.work_entity_ray(
            None,
            body,
            mouth + turn * set.into * floor,
            turn * set.into,
            costs * deeper,
            LEANS * DT,
            locked,
            WorkRay::Past,
            None,
            WorkLay::HeapAt(mouth - turn * set.into * (2.0 * bit.radius)),
        );
        if let Some(done) = done.filter(|d| d.pieces == 1) {
            set.on -= done.recenter_shift;
            self.bores.insert(by, set);
        }
    }

    /// Whether the wood is in a vice, or stands fast by itself.
    fn held_still(&self, piece: EntityId) -> bool {
        let fast = |i: usize| self.world.bodies[i].structure.held_fast(0);
        self.in_vice(piece) || self.index(piece).is_none_or(fast)
    }

    /// How fast the wood turns about the way `into` it (rad/s).
    fn spins(&self, piece: EntityId, into: DVec3) -> f64 {
        self.index(piece).map_or(0.0, |i| {
            let s = &self.world.bodies[i].structure;
            s.angular_velocity[0].dot(into)
        })
    }

    /// If nothing holds it, the wood is turned about the bit that is `into` it at `on`, going round so
    /// fast (rad/s), as hard as that cuts (N·m), for so long (s): no faster than the bit, and it stays
    /// where the hands hold that (`held`). Whether it goes round.
    fn turns_with(
        &mut self,
        piece: EntityId,
        (on, held): (DVec3, DVec3),
        into: DVec3,
        (fast, torque, time): (f64, f64, f64),
    ) -> bool {
        let Some(i) = self.index(piece).filter(|_| !self.held_still(piece)) else {
            return false;
        };
        let s = &self.world.bodies[i].structure;
        let (mass, turn) = (s.masses()[0], s.orientation[0]);
        let own = turn.conjugate() * into;
        let about = own.dot(s.inertia_of(0) * own);
        let off = on - s.position[0];
        let spins = s.angular_velocity[0].dot(into);
        let arm = off.reject_from(into).length_squared();
        let couple = (torque * time).min((fast - spins).max(0.0) * (about + mass * arm));
        let out = into.any_orthonormal_vector();
        let round = into.cross(out) * (0.5 * couple);
        self.world.apply_impulse(i, 0, round, on + out);
        self.world.apply_impulse(i, 0, -round, on - out);
        // (Turned about its own middle by that, it is held at the bit: so it goes round there.)
        let s = &self.world.bodies[i].structure;
        let slips = s.velocity[0] + s.angular_velocity[0].cross(off) - (held - on) / (2.0 * time);
        let holds = slips.reject_from(into) / (1.0 / mass + arm / about);
        let holds = holds.clamp_length_max(HOLDS * time);
        self.world.apply_impulse(i, 0, -holds, on);
        spins > SPINS
    }
}

#[cfg(test)]
#[path = "bore_tests.rs"]
mod tests;
