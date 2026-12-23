//! The hands holding a load (G2.10, ADR-0036): a grip solved with the physics
//! (`creeer_physics::world::grip`) from the point held to where the hands mean it, as stiff as
//! a hand moving what it means to (critically damped at 8 Hz for the load's mass and moment:
//! settled in about a tenth of a second whatever it weighs), its pull at most the hands'
//! strength and its torque at most the wrist's (one hand) or the two hands' grip. Where they
//! mean it: where the player steers it (`Carry::input`), held still in the world (steady), or
//! by themselves before the body (elbow height, a forearm out; a tool by the side). The hands
//! bring it there along a plan that is critically damped too and no faster than their spare
//! strength accelerates it, its weight and that acceleration held up as planned; the body bears
//! their pull back. A load too heavy lags or sags; one torn out of their reach for half a second
//! drops. (G1.4f's soft arms, 445 N/m applied as the step's load, rang a 15 kg box at 0.87 Hz:
//! the user saw what they held float, lag, spin and pass through them.)

use super::carry::{Carry, TURNING, WRIST, facing_frame};
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_physics::world::grip::Grip;
use creeer_physics::world::joint::ARM;
use creeer_sim::{carry, reach};

#[path = "hands_plan.rs"]
mod plan;

/// The grip's frequency (Hz): `carry::GRIP_HZ` (8 Hz heavy, 14 Hz light one-handed), shared
/// with the steered plan's derived speed caps in `creeer_sim::carry`. One hand or two is
/// `carry::two_hands` (shared with the client's predicted grip).
/// How far beyond the arms' reach of the shoulders the point held may be (m: the body moved
/// away from it, or it was pulled away) for how many ticks (half a second) before it drops.
const OUT_OF_REACH: f64 = 0.35;
const TORN: u32 = 30;
/// How fast the body turns the way it goes, at most (rad/s): as the drawn body turns.
const TURN: f64 = 8.0;
/// A slender load (`carry::SLENDER`) held at its end and too long to follow the hands is moved
/// along hand over hand at this speed (m/s).
const HAND_OVER_HAND: f64 = 0.5;
/// Pushing a slender load forward this hard (N) and it does not go: hand over hand along it.
const PUSHING: f64 = 40.0;

/// The most torque two hands hold a load's turn with (N·m): each half the strength at half
/// the drawn span for a load `length` m long (`carry::two_hand_torque`: the same span the
/// steered hold and the client's drawn hands use, not a fixed shoulder width).
pub(super) fn grip(length: f64) -> f64 {
    carry::two_hand_torque(length)
}

/// Minimum horizontal clearance from the avatar's body axis while steered (m).
const STEERED_BODY_CLEAR: f64 = 0.25;

impl ServerWorld {
    /// Before the step: each carrier's hands grip their load where they mean it; one fallen,
    /// or whose load is gone, lets go.
    pub(super) fn carry_before(&mut self) {
        let carriers: Vec<EntityId> = self.carrying.keys().copied().collect();
        for by in carriers {
            let load = self.carrying.get(&by).map(|c| c.load);
            let (Some(i), Some(b)) = (self.index(by), load.and_then(|l| self.index(l))) else {
                self.let_go(by);
                continue;
            };
            if self.people.get(&by).is_some_and(people::Person::fallen) {
                self.let_go(by);
                continue;
            }
            self.hold(i, b, by);
        }
    }

    /// Avatar `by` (body `i`) grips its load (body `b`) this step.
    fn hold(&mut self, i: usize, b: usize, by: EntityId) {
        let mass = self.mass_of(b);
        let s = &self.world.bodies[i].structure;
        let (centre, v) = (s.position[0], s.velocity[0]);
        let up = character::plumb(&self.world, centre);
        let gravity =
            (self.world.planet.as_ref()).map_or(-up * 9.806_65, |g| g.acceleration(centre));
        // The load's inertia as the body was built with it (its shape's tensor, a
        // solid's cell-integrated tensor): the one tensor both sides steer by — the
        // client replicates shape+mass (or the solid's cells) and derives the same
        // tensor for its predicted turn, so server and client turn limits agree.
        let node = self.carrying.get(&by).expect("a carrier").node;
        let stored = self.world.bodies[b].structure.inertia_of(node);
        let inertia = if stored.x_axis.x + stored.y_axis.y + stored.z_axis.z > 0.0 {
            stored
        } else {
            DMat3::IDENTITY * (mass * 0.01)
        };
        let moments = [inertia.x_axis.x, inertia.y_axis.y, inertia.z_axis.z];
        let largest = moments.iter().copied().fold(0.0, f64::max);
        let least = moments.iter().copied().fold(f64::MAX, f64::min);
        // The other hand at work (fastening what this one holds steady): held in one. Nailed
        // while held, it is held still where it is until let go (G2.11).
        let busy = self.building.under_way.contains_key(&by);
        let pinned = self.building.pinned.contains(&by);
        let c = self.carrying.get_mut(&by).expect("a carrier");
        // Aimed, a thing is held at its balance point (its node's centre: the hands find it, as a
        // beam is carried by its middle), so it sits steady where it is aimed, never drooping
        // (the user, 2026-10-30: "only limit what you can lift"); a tool too, which is aimed only
        // to be put down: by its haft a saw swung about for a second on its way. By
        // themselves the hands hold it where it was taken (a pole raised by its end).
        // (Its plan moved with the grip, to where the hands now hold: else it lurched by the
        // shift.)
        if c.input.is_some() && c.grip != DVec3::ZERO {
            c.plan.at -= c.plan.turn * c.grip;
            c.grip = DVec3::ZERO;
        }
        // Aimed, long timbers (>= 1.5 m) and heavier loads (>= 3 kg) use both hands for leverage;
        // light sticks, branches, and stones stay naturally in the right hand.
        let radius = (self.world.bodies[b].shapes.iter())
            .map(|(_, s)| s.bounding_radius())
            .fold(0.0, f64::max);
        let two_hands = carry::two_hands(radius, mass);
        if c.input.is_some() && !c.tool && two_hands {
            c.one_hand = false;
        }
        // The body turns the way it goes, no faster than it is drawn turning.
        let going = v.reject_from(up);
        if going.length() > TURNING {
            let want = going.normalize();
            let angle = c.facing.angle_between(want) * up.dot(c.facing.cross(want)).signum();
            let step = angle.clamp(-TURN * DT, TURN * DT);
            c.facing = (DQuat::from_axis_angle(up, step) * c.facing).normalize();
        }
        let l = &self.world.bodies[b].structure;
        let held = l.position[c.node] + l.orientation[c.node] * c.grip;
        let steered = c.input.is_some();
        let one_hand = c.one_hand || busy;
        let torque = if one_hand {
            WRIST
        } else if steered {
            carry::two_hand_torque(2.0 * radius)
        } else {
            grip(2.0 * radius)
        };
        let turning = (torque, largest);
        let held_turn = l.orientation[c.node];
        let still = busy || pinned || c.input.is_some_and(|h| h.steady);
        let (target, turn) = Self::meant(c, (centre, up), busy || pinned, (held, held_turn));
        let (plan, rest_share, target_velocity) = if steered {
            let supports = if still {
                Vec::new()
            } else {
                self.world.supports(b)
            };
            let c = self.carrying.get_mut(&by).expect("a carrier");
            let step = Self::directly(
                c,
                (centre, v, up),
                (target, turn),
                (held, held_turn),
                &supports,
                still,
                turning,
            );
            (DVec3::ZERO, step.rest_share, step.world_velocity)
        } else {
            let a = Self::planned(
                c,
                (target - centre, turn, held - centre, held_turn),
                mass,
                (gravity, turning),
            );
            (a, 0.0, v + c.plan.velocity)
        };
        let c = self.carrying.get(&by).expect("a carrier");
        let strength = if steered && c.tool {
            mass * gravity.length() + carry::LAID_WITH
        } else if one_hand {
            0.5 * carry::STRENGTH
        } else {
            carry::STRENGTH
        };
        // Its weight and the plan's acceleration held up as planned: the target raised by
        // what the spring then pulls with (capped with the rest). When resting on a support,
        // gravity compensation relaxes smoothly so the support carries the part's weight.
        let hz = if steered && one_hand {
            carry::GRIP_HZ_LIGHT
        } else {
            carry::GRIP_HZ
        };
        let w = 2.0 * std::f64::consts::PI * hz;
        let k = mass * w * w;
        let (turn_stiffness, turn_damping) = if steered {
            Grip::principal_turn(moments, w)
        } else {
            let turn_k = largest * w * w / (2.0 * ARM * ARM);
            ([turn_k; 3], [2.0 * turn_k / w; 3])
        };
        let gravity_comp = gravity * (1.0 - rest_share);
        let grip = Grip {
            a: (b, c.node),
            at_a: c.grip,
            target: centre + c.plan.at + (plan - gravity_comp) * (mass / k),
            target_velocity,
            turn: c.plan.turn,
            spin: c.plan.spin,
            stiffness: k,
            damping: 2.0 * mass * w,
            most: strength,
            turn_stiffness,
            turn_damping,
            most_torque: torque,
        };
        let (node, pull) = (c.node, c.pull);
        // A pole held at its end too long to follow: the hands move along it.
        if least < carry::SLENDER * largest && !steered {
            let l = &self.world.bodies[b].structure;
            let (lc, lq) = (l.position[node], l.orientation[node]);
            let k_axis = (0..3).fold(0, |m, k| if moments[k] < moments[m] { k } else { m });
            let axis = DVec3::AXES[k_axis];
            let half =
                (self.world.bodies[b].shapes.first()).map_or(0.0, |(_, s)| s.extent(lq, lq * axis));
            let c = self.carrying.get_mut(&by).expect("a carrier");
            let held = lc + lq * c.grip;
            // Lagging behind where the hands mean to be, the way the body faces (walked under
            // it, a pole's end can rise no higher than the hands reach): they move along it
            // that way, hand over hand. (Towards the point of it nearest where they meant to be,
            // they stayed at the very end of a pole raised overhead, and it stalled at 42°.)
            let gap = (target - held).dot(c.facing);
            // (Or pushing it forward and it does not go: 200 N into a pole whose end could rise
            // no higher held the walker in place, the gap closed.)
            let push = c.pull.dot(c.facing);
            if gap.abs() > 0.05 || push > PUSHING {
                let ahead = if push > PUSHING { 1.0 } else { gap.signum() };
                let way = (lq * axis).dot(c.facing).signum() * ahead;
                let next = c.grip.dot(axis) + way * HAND_OVER_HAND * DT;
                c.grip = axis * next.clamp(-half, half) + c.grip.reject_from(axis);
            }
        }
        let grip = Grip {
            at_a: self.carrying.get(&by).map_or(grip.at_a, |c| c.grip),
            ..grip
        };
        self.world.add_grip(grip);
        // The body bears the hands' last pull back, at its centre (its moment about the body
        // is not on it: given as the step's load, it set the body turning against its balance).
        let held = self.world.bodies[i].held;
        self.world.bodies[i].wake();
        self.world.bodies[i].held = true;
        self.world.bodies[i].structure.load[0] -= pull;
        self.reactions.push(character::Reaction {
            body: i,
            node: 0,
            force: -pull,
            torque: DVec3::ZERO,
            held,
            mass: None,
        });
        self.world.bodies[b].held = true;
    }

    /// Where carrier `c`'s hands mean the grip, and the load's turn: as the player steers it
    /// (held still where it was when steadied or while it is fastened), or by themselves before
    /// the body (by the side, a tool); within the arms' reach of the shoulders.
    fn meant(
        c: &mut Carry,
        (centre, up): (DVec3, DVec3),
        busy: bool,
        (held, held_turn): (DVec3, DQuat),
    ) -> (DVec3, DQuat) {
        // Fastening it (the other hand at work), held still where it was: the player need not
        // steady it first (G2.10, the user: "i cant get things to fasten").
        let still = busy || c.input.is_some_and(|h| h.steady);
        let (target, turn) = match c.input {
            // Where it is, not where the plan was: a beam resting on two posts' tops lay a few
            // centimetres from where it was aimed, and held at the plan while nailed, it was
            // lifted 4 cm off them and the nail found nothing to fasten (G2.10).
            _ if still => *c.steady.get_or_insert((held, held_turn)),
            // (The player steers the load's own place and turn; the hands hold it at the grip.)
            Some(h) => (centre + h.offset + h.turn * c.grip, h.turn),
            None => {
                let at = if c.tool {
                    let side = carry::at_side(centre, up, c.facing);
                    if let Some(first) = Self::taken_up(c, (centre, up), side, (held, held_turn)) {
                        return first;
                    }
                    side
                } else {
                    carry::held_out(centre, up, c.facing, c.ahead)
                };
                (at, facing_frame(c.facing, up) * c.turn)
            }
        };
        if still {
            // Held still where it is (the other hand at work): not pulled clear of the body or
            // within the placing reach of the eyes, which dragged a beam 7 cm off two posts as its
            // holder swayed back while nailing it (G2.10). Too far, it is torn from the hands.
            return (target, turn);
        }
        c.steady = None;
        // Clear of the body: steered holds compute live clearance from the part's current
        // orientation on the client (the grab-time `c.ahead` would lock a beam 1.8 m away even
        // after turning it sideways), so the server only keeps the grip clear of the torso axis.
        let min_out = if c.input.is_some() {
            STEERED_BODY_CLEAR
        } else {
            c.ahead
        };
        let out = (target - centre).reject_from(up);
        let target = if out.length() < min_out && !c.tool {
            let way = out.try_normalize().unwrap_or(c.facing);
            target + way * (min_out - out.length())
        } else {
            target
        };
        // Aimed by the player, within the placing reach of the eyes (the user, 2026-10-30: "a
        // couple of metres, later ... an arm extender"); by themselves, within the arms' reach.
        if c.input.is_some() {
            let eye = reach::eye(centre, up);
            let off = target - eye;
            let target = eye + off * (reach::PLACING / off.length().max(reach::PLACING));
            return (target, turn);
        }
        (reach::within_arms(centre, up, target), turn)
    }

    /// Where a tool being taken up is brought first: straight up as it lay, then over to the
    /// `side` at that height; none once it is nearly there.
    fn taken_up(
        c: &mut Carry,
        (centre, up): (DVec3, DVec3),
        side: DVec3,
        (held, held_turn): (DVec3, DQuat),
    ) -> Option<(DVec3, DQuat)> {
        /// So near its height it goes over, and so near the side it comes down (m).
        const RISEN: f64 = 0.06;
        const BESIDE: f64 = 0.2;
        let (high, left) = c.lift?;
        let aside = (held - side).reject_from(up);
        if left == 0 || aside.length() < BESIDE {
            c.lift = None;
            return None;
        }
        c.lift = Some((high, left - 1));
        let over = |p: DVec3| centre + (p - centre).reject_from(up) + up * high;
        let risen = (held - centre).dot(up) > high - RISEN;
        Some(if risen {
            let turn = facing_frame(c.facing, up) * c.turn;
            (reach::within_arms(centre, up, over(side)), turn)
        } else {
            (reach::within_arms(centre, up, over(held)), held_turn)
        })
    }

    /// After the step: each carrier's hands' pull (the body bears it next step), and a load
    /// out of their reach for half a second drops; the grips come off.
    pub(super) fn carry_after(&mut self) {
        self.grip_holds_twist();
        let carriers: Vec<EntityId> = self.carrying.keys().copied().collect();
        let mut dropped = Vec::new();
        for by in carriers {
            let Some(b) = self.carrying.get(&by).and_then(|c| self.index(c.load)) else {
                continue;
            };
            let Some(grip) = self.world.grips().iter().find(|g| g.a.0 == b).copied() else {
                continue;
            };
            let (force, _) = grip.pull(&self.world);
            let s = &self.world.bodies[b].structure;
            let held = s.position[grip.a.1] + s.orientation[grip.a.1] * grip.at_a;
            let eye = self.index(by).map_or(held, |i| {
                let centre = self.world.bodies[i].structure.position[0];
                reach::eye(centre, character::plumb(&self.world, centre))
            });
            let shoulders = self.index(by).map_or(held, |i| {
                let centre = self.world.bodies[i].structure.position[0];
                let up = character::plumb(&self.world, centre);
                reach::stooped(reach::shoulders(centre, up), up, held)
            });
            let c = self.carrying.get_mut(&by).expect("a carrier");
            c.pull = force;
            // Aimed by the player, it reaches as far as it is placed from the eyes.
            let steered = c.input.is_some();
            let (from, least) = if steered {
                ((held - eye).length(), reach::PLACING)
            } else {
                ((held - shoulders).length(), reach::ARM)
            };
            // Aimed, it is torn only beyond the placing reach (the reach found while it lay
            // before it was aimed, from the shoulders, dropped a post held 2 m off: G2.10).
            c.reach = if steered {
                least
            } else {
                c.reach.min(from.max(least))
            };
            c.torn = if from > c.reach + OUT_OF_REACH {
                c.torn + 1
            } else {
                0
            };
            if c.torn >= TORN {
                dropped.push(by);
            }
        }
        self.world.clear_grips();
        for by in dropped {
            self.let_go(by);
        }
    }
}
