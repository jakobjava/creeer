//! Carrying and throwing (G1.4f, ADR-0027; held firmly since G2.10, ADR-0036): a player grabs
//! what they reach (G1.4d's checks) and holds it at the point grabbed, in one hand or two as
//! its weight and its lever about the hand need. The hands grip it firmly (`hands.rs`: a grip
//! solved with the physics, as stiff as a hand moving what it means to, capped by the hands'
//! strength and the wrist's or the two hands' torque), where the player steers it (the view,
//! the wheel, the turning keys: `creeer_net::message::Hold`), or by themselves before the body.
//! A load too heavy lags and sags; it drops only when torn out of their reach. A throw lets
//! go, the load given the speed of an overarm throw of its mass (`carry::throw_speed`), the
//! thrower its reaction.

use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::{Hold, Target};
use creeer_sim::carry::{self, facing_frame};

/// Below this speed the body keeps facing as it did (m/s).
const TURNING: f64 = 0.3;
/// How fast the body turns the way it goes, at most (rad/s); and the way its player says it
/// faces, as it is then drawn turning (ADR-0140).
const TURN: f64 = 8.0;
const TURN_TOLD: f64 = 3.0;
/// How far a load clears the body's front, held (m).
const CLEAR: f64 = 0.01;
/// The most one hand carries comfortably (kg: men's one-handed carrying, 9–10 kg): a load
/// heavier, or levered more about the hand (past the wrist's torque, [`carry::WRIST`] in
/// `creeer_sim`), takes both hands.
const ONE_HAND: f64 = 9.0;
pub(super) use carry::WRIST;

/// How high a tool is lifted off what it lies on before it is drawn in to the side (m: over its own
/// reach as it turns), and for how long at most (ticks). (Drawn straight in, a saw caught in the
/// bench it lay on in two of eight takes, and hung there up to 0.94 m from the hand; 2026-12-23.)
const LIFT: f64 = 0.35;
const LIFTING: u32 = 75;
/// What was just taken hold of is held where it lies so long (ticks) for whoever took it to lead
/// it away: drawn to the body meanwhile, a tool hopped up and back down to where they had it
/// (ADR-0140), and a board went at the strip on the bench's edge at 0.9 m/s (ADR-0156).
pub(super) const AWAITS: u32 = 20;
/// And the first few of them whoever took it: the inputs on their way do not say yet that a player
/// leads it.
const TAKEN: u32 = 6;

/// A load carried.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Carry {
    pub(super) load: EntityId,
    pub(super) node: usize,
    /// The point the hands hold, in the load's node frame (moved along a slender load's axis
    /// hand over hand: `hands.rs`).
    pub(super) grip: DVec3,
    /// The same as it was taken: a tool's handle.
    pub(super) taken: DVec3,
    /// Its turn from the way the body faced (`facing_frame`) when taken: kept as the body
    /// turns while the player does not steer it.
    pub(super) turn: DQuat,
    /// How far before the body's axis the hands hold it by themselves (m).
    pub(super) ahead: f64,
    /// The way the body faces (horizontal), and how fast it turns (rad/s, about up).
    pub(super) facing: DVec3,
    /// The way its player says it faces (zero: not told, the way it goes).
    pub(super) faces: DVec3,
    pub(super) spin: f64,
    /// Held in one hand (the right), or two.
    pub(super) one_hand: bool,
    /// A made tool, carried in the right hand by the side, its haft forward (G1.6d).
    pub(super) tool: bool,
    /// A tool on its way to the side is lifted off what it lay on first: how high (m, over the
    /// body's middle), and for how many ticks yet at most (`hands.rs`).
    pub(super) lift: Option<(f64, u32)>,
    /// For how many ticks yet it is held where it was taken, until it is steered (by a player who
    /// says which way they face).
    pub(super) waits: u32,
    /// Where the player steers it this tick, if they do.
    pub(super) input: Option<Hold>,
    /// Held still in the world (steady, H): where the grip and how turned.
    pub(super) steady: Option<(DVec3, DQuat)>,
    /// The hands' plan: where they bring the grip and how fast, the load's turn and spin.
    pub(super) plan: Plan,
    /// What the hands pulled the load with over the last step (N): the body bears it back.
    pub(super) pull: DVec3,
    /// Ticks it has been out of the hands' reach.
    pub(super) torn: u32,
    /// How far from the shoulders the point held may be (m): as far as it was taken from (a
    /// thing on the ground, the body bent to it), closing to the arms' reach as it comes in.
    pub(super) reach: f64,
    /// Smoothed weight-transfer share (0 = carried in air, 1 = weight resting on supports):
    /// ramps smoothly when pressing down onto surfaces and drops immediately on lift-off,
    /// eliminating 60 Hz contact flicker without extra collision queries.
    pub(super) rest_share: f64,
    /// What clients were last told of the grip (`grip_told.rs`).
    pub(super) told: Option<super::grip_told::Told>,
}

/// Where the hands are bringing what they hold: the grip's place and speed relative to the body's
/// centre (planned in the body's frame: planned in the world, its spare-strength limit held the
/// load back as the body walked off, and 45 kg was yanked from behind and tipped it over).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plan {
    pub(super) at: DVec3,
    pub(super) velocity: DVec3,
    pub(super) turn: DQuat,
    pub(super) spin: DVec3,
    /// Whether it is where the hands mean it (within a few centimetres): lifted.
    pub(super) there: bool,
}

impl Carry {
    /// Aimed, a thing is held at its balance point (its node's centre: the hands find it, as a beam
    /// is carried by its middle), so it sits steady where it is aimed, never drooping (the user,
    /// 2026-10-30: "only limit what you can lift"); a tool too, which is aimed only to be taken up
    /// and put down: by its haft a saw swung about for a second on its way. By themselves the hands
    /// hold it where it was taken (a pole raised by its end; a tool by its handle, again once it is
    /// up: ADR-0140).
    pub(super) fn grips(&mut self) {
        let grip = match self.input {
            Some(_) => DVec3::ZERO,
            None if self.tool => self.taken,
            None => self.grip,
        };
        // (Its plan moves with the grip, to where the hands now hold: else it lurched by the shift.)
        self.plan.at += self.plan.turn * (grip - self.grip);
        self.grip = grip;
    }

    /// The carrier, going `v` (m/s), turns the way it says it faces, or the way it goes.
    pub(super) fn turns(&mut self, v: DVec3, up: DVec3) {
        let going = v.reject_from(up);
        let (want, turn) = match self.faces.reject_from(up).try_normalize() {
            Some(told) => (told, TURN_TOLD),
            None if going.length() > TURNING => (going.normalize(), TURN),
            None => return,
        };
        let angle = self.facing.angle_between(want) * up.dot(self.facing.cross(want)).signum();
        let step = angle.clamp(-turn * DT, turn * DT);
        self.facing = (DQuat::from_axis_angle(up, step) * self.facing).normalize();
    }
}

impl ServerWorld {
    /// Avatar `by` grabs `target` (its tick the world's), putting away the tool in hand.
    pub(super) fn grab(&mut self, by: EntityId, target: &Target) -> Result<(), String> {
        target.body.ok_or("nothing to hold on the ground")?;
        let reached = self.reached(by, target.body, target.at, target.seen)?;
        let load = reached.body.ok_or("nothing to hold")?;
        self.take_hold(by, load, reached.point)
    }

    /// Avatar `by` takes body `load`'s node in hand, gripping it at `point`.
    pub(super) fn take_hold(
        &mut self,
        by: EntityId,
        (load, node): (usize, usize),
        point: DVec3,
    ) -> Result<(), String> {
        let i = self.index(by).ok_or("no such avatar")?;
        self.players[i].clone().ok_or("only a player grabs")?;
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        if self.carrying.contains_key(&by) {
            return self.take_beside(by, load);
        }
        let id = self.ids[load];
        if self.players[load].is_some() || self.carrying.values().any(|c| c.load == id) {
            return Err("not to be carried".into());
        }
        // Two hands can raise at least one end of what weighs up to twice their strength (its
        // other end resting where it lies); beyond, nothing moves it. What stands on it counts:
        // a hearth's floor does not come up from under its walls and its fire.
        let (mass, all) = (self.mass_of(load), self.burden(load));
        let s = &self.world.bodies[i].structure;
        let centre = s.position[0];
        let up = character::plumb(&self.world, centre);
        let g = (self.world.planet.as_ref()).map_or(9.806_65, |p| p.acceleration(centre).length());
        if all * g > 2.0 * carry::STRENGTH {
            return Err(format!("{all:.0} kg: too heavy to move"));
        }
        let facing = (point - centre)
            .reject_from(up)
            .normalize_or(up.any_orthonormal_vector());
        let l = &self.world.bodies[load].structure;
        let (c, q) = (l.position[node], l.orientation[node]);
        // A made tool in one hand at its balance, its haft forward; anything else where grabbed.
        let tool = match self.items.bodies.get(&id) {
            Some(creeer_sim::items::Item::Made(a)) => {
                let (_, centroid) = super::item_bodies::made_hull(a);
                Some((a.grip_offset() - centroid, a.is_swung()))
            }
            _ => None,
        };
        let swung = tool.is_some_and(|(_, swung)| swung);
        let tool = tool.map(|(grip, _)| grip);
        let grip = tool.unwrap_or(q.conjugate() * (point - c));
        // One hand for what is light and levered little about it; else both.
        let lever = (q * grip).reject_from(up).length();
        let one_hand = tool.is_some() || (mass <= ONE_HAND && mass * g * lever <= WRIST);
        let ahead = match tool {
            Some(_) => carry::forearm(),
            None => self.ahead((load, node), point, i, facing),
        };
        self.vice_lets_go(id)?;
        if self.world.bodies[load].structure.held_fast(node) && self.bears_a_shaft(id) {
            return Err("it stands fast".into());
        }
        self.shaft_lets_go(id);
        self.carrying.insert(
            by,
            Carry {
                load: id,
                node,
                grip,
                taken: grip,
                // (A tool's haft, its x, the way the body faces.)
                turn: match tool {
                    Some(_) => carry::tool_ahead(swung),
                    None => facing_frame(facing, up).conjugate() * q,
                },
                ahead,
                facing,
                faces: DVec3::ZERO,
                spin: 0.0,
                one_hand,
                tool: tool.is_some(),
                // (From lower than its own reach under the side, the way there is up already.)
                lift: (tool.is_some() && (c - carry::at_side(centre, up, facing)).dot(up) > -LIFT)
                    .then(|| ((c - centre).dot(up) + LIFT, LIFTING)),
                waits: AWAITS + TAKEN,
                input: None,
                steady: None,
                plan: Plan {
                    at: c + q * grip - centre,
                    velocity: DVec3::ZERO,
                    turn: q,
                    spin: DVec3::ZERO,
                    there: false,
                },
                pull: DVec3::ZERO,
                torn: 0,
                reach: f64::INFINITY,
                rest_share: 0.0,
                told: None,
            },
        );
        self.grip_taken(by);
        // What the hands hold passes the body's box (one box is no chest and arms: held against
        // it, a 30 kg box rubbed along it and was carried at 0.40 m/s); the hands keep it clear
        // of the body (`hands.rs`).
        self.world.let_pass(i, load);
        // (Told anew, the load is no longer predicted on its own: in the hands.) The player is
        // told what the hands hold (G1.6).
        self.changed.push(by);
        self.changes_hands(id);
        self.items.changed.insert(by);
        Ok(())
    }

    /// Lets go of the load, if any.
    pub(super) fn let_go(&mut self, by: EntityId) {
        if let Some(c) = self.carrying.remove(&by) {
            // (Once it is out of the body's box: `parting.rs`.)
            self.part((by, c.load));
            self.vice_takes(c.load);
            self.changed.push(by);
            self.changes_hands(c.load);
            self.items.changed.insert(by);
            // Nailed while held, it was kept still until now (`building_held.rs`).
            self.building.pinned.remove(&by);
        }
    }

    /// Avatar `by` throws its load along `direction`.
    pub(super) fn throw(&mut self, by: EntityId, direction: DVec3) -> Result<(), String> {
        if !direction.is_finite() || direction.length_squared() < 1e-12 {
            return Err("no way to throw".into());
        }
        let c = self.carrying.get(&by).ok_or("nothing in hand")?;
        let (a, b, node) = (
            self.index(by).ok_or("no such avatar")?,
            self.index(c.load).ok_or("gone")?,
            c.node,
        );
        let point = self.world.bodies[b].structure.position[node];
        self.let_go(by);
        let mass = self.mass_of(b);
        let thrower = self.world.bodies[a].structure.velocity[0];
        let now = self.world.bodies[b].structure.velocity[node];
        let want = thrower + direction.normalize() * carry::throw_speed(mass);
        let impulse = (want - now) * mass;
        self.world.apply_impulse(b, node, impulse, point);
        let centre = self.world.bodies[a].structure.position[0];
        self.world.apply_impulse(a, 0, -impulse, centre);
        Ok(())
    }

    /// What avatar `by` carries, if anything.
    pub fn carried(&self, by: EntityId) -> Option<EntityId> {
        self.carrying.get(&by).map(|c| c.load)
    }

    /// Whether entity `id` is carried by someone (not then predicted by a client on its own).
    pub fn in_hands(&self, id: EntityId) -> bool {
        self.carrying.values().any(|c| c.load == id) || self.beside(id)
    }

    /// Whether avatar `by`'s hands have lifted their load to where they hold it (for scripts:
    /// people lift, then walk off).
    pub fn lifted(&self, by: EntityId) -> bool {
        self.carrying.get(&by).is_some_and(|c| c.plan.there)
    }

    /// After a save is loaded (who carried what is not saved): the joints the hands held with
    /// before G1.4f's compliant hands let go: any joint between an avatar and a body not its own
    /// ragdoll's.
    pub(super) fn let_go_after_load(&mut self) {
        let parts: Vec<usize> = (self.people.values())
            .flat_map(|p| p.parts.iter())
            .filter_map(|id| self.index(*id))
            .collect();
        let avatar = |i: usize| self.players[i].is_some();
        let held: Vec<usize> = (self.world.joints().iter().enumerate())
            .filter(|(_, j)| {
                let b = j.b.map(|b| b.0);
                (avatar(j.a.0) && b.is_some_and(|b| !parts.contains(&b)))
                    || (b.is_some_and(avatar) && !parts.contains(&j.a.0))
            })
            .map(|(k, _)| k)
            .collect();
        for k in held.into_iter().rev() {
            self.world.remove_joint(k);
        }
        // And the loads the hands held passing their bodies meet them again (a world handed
        // over whole, not read from bytes, keeps the pairs let pass).
        let avatars: Vec<usize> = (0..self.players.len()).filter(|&a| avatar(a)).collect();
        for a in avatars {
            for b in (0..self.world.bodies.len()).filter(|b| !parts.contains(b) && *b != a) {
                // (Laid down half inside them as it was saved: as `parting.rs` has it.)
                if self.world.touches_body(b, a, -0.01) {
                    self.part((self.ids[a], self.ids[b]));
                } else {
                    self.world.let_collide(a, b);
                }
            }
        }
    }

    /// Body `index`'s mass (kg): its nodes', but those held fast (a post's ground, a tree's
    /// axis: held on to once nailed to a set post, an infinite mass made the grip's stiffness
    /// NaN, G2.11 B2).
    pub(super) fn mass_of(&self, index: usize) -> f64 {
        let s = &self.world.bodies[index].structure;
        (0..s.node_count())
            .filter(|&n| !s.held_fast(n) && self.tied_tree(index, n).is_none())
            .map(|n| self.world.effective_mass(index, n, s.position[n], DVec3::X))
            .sum()
    }

    /// What rises with body `index` if it is lifted (kg): itself and all that rests on it.
    fn burden(&self, index: usize) -> f64 {
        let up = character::plumb(&self.world, self.world.bodies[index].structure.position[0]);
        let (mut on, mut next) = (vec![index], 0);
        while let Some(&i) = on.get(next) {
            for t in self.world.touching(i, 0.002) {
                let Some((o, _)) = t.other.filter(|_| t.normal.dot(up) < -0.5) else {
                    continue;
                };
                if self.players[o].is_none() && !on.contains(&o) {
                    on.push(o);
                }
            }
            next += 1;
        }
        // (What is held fast does not rise, and weighs nothing on the hands.)
        (on.into_iter().map(|i| self.mass_of(i)))
            .filter(|m| m.is_finite())
            .sum()
    }

    /// How far before the body's axis (of body `a`) the hands hold the load (`load`'s node,
    /// taken at `grab`), facing `facing` (m): a forearm, or farther if the load would not then
    /// clear the body's front (a load held inside the body burst out of it when let go).
    fn ahead(&self, (load, node): (usize, usize), grab: DVec3, a: usize, facing: DVec3) -> f64 {
        let body = &self.world.bodies[load];
        let (c, q) = (
            body.structure.position[node],
            body.structure.orientation[node],
        );
        let a = &self.world.bodies[a];
        let extent = |shapes: &[(usize, creeer_physics::world::shape::Shape)], turn, way| {
            (shapes.iter())
                .map(|(_, shape)| shape.extent(turn, way))
                .fold(0.0, f64::max)
        };
        // The load's side towards the body, and the body's own front that way (its box never
        // turns: its side, or its front).
        let near = extent(&body.shapes, q, -facing);
        let front = extent(&a.shapes, a.structure.orientation[0], facing);
        (front + CLEAR + near + (grab - c).dot(facing)).max(carry::forearm())
    }
}
