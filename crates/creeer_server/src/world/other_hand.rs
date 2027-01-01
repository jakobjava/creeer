//! The other hand holds a thing too (ADR-0170): while one hand has something light in it, the free
//! one takes up a second thing and holds it before the body, as a person holds the stone they strike
//! flakes from, or what they bind to a haft. It is the same grip as where that hand steadies what
//! lies there (`steadying.rs`), one hand's strength and one wrist's torque at most, only its place is
//! before the breast and goes with the body. Any thing one hand holds, for anything done with it.
//!
//! Left alone in the hands (the first thing put down, or thrown), it is what they hold.

use super::steadying::Steadied;
use super::*;
use creeer_math::det;
use creeer_math::glam::DQuat;
use creeer_physics::world::grip::Grip;
use creeer_sim::{carry, reach};

/// Where it is held: down from the shoulders, before them and to the free hand's side (m: before the
/// breast, the elbow bent, where both hands work and the eyes rest on it without the head bowed).
const PLACE: DVec3 = DVec3::new(0.03, -0.20, 0.45);
/// How fast it is brought there (rad/s, critically damped: there in half a second).
const COMES: f64 = 8.0;
/// Pushed this far out of the hand (m), it is out of it.
const TORN: f64 = 0.45;

/// Where the free hand is bringing what it holds, in the body's frame (its left, up, ahead).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Borne {
    at: DVec3,
    going: DVec3,
    /// Its turn from the way the body faces.
    turn: DQuat,
}

/// The body's frame: x its left, y up, z the way it faces.
fn body_frame(up: DVec3, facing: DVec3) -> DQuat {
    let left = up.cross(facing).normalize_or(up.any_orthonormal_vector());
    DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(
        left,
        up,
        left.cross(up),
    ))
}

impl ServerWorld {
    /// Whether avatar `by`'s other hand can take one more thing: one hand has something, the other
    /// nothing.
    pub(super) fn other_hand_free(&self, by: EntityId) -> bool {
        self.hand_free(by) && !self.bears_beside(by)
    }

    /// Whether avatar `by`'s other hand holds a thing up.
    fn bears_beside(&self, by: EntityId) -> bool {
        (self.steadied.held.get(&by)).is_some_and(|s| s.borne.is_some())
    }

    /// Whether `id` is held in someone's other hand.
    pub(super) fn beside(&self, id: EntityId) -> bool {
        (self.steadied.held.values()).any(|s| s.thing == id && s.borne.is_some())
    }

    /// Why the other hand could not take `item` up as it lies, if it could not (so that nothing is
    /// made a body for it).
    pub(super) fn not_beside(&self, item: &creeer_sim::items::Item) -> Option<String> {
        if item.mass() > carry::BESIDE.1 {
            return Some("too heavy for one hand".into());
        }
        (super::laid::half(item).length() > carry::BESIDE.0).then(|| "not with one hand".into())
    }

    /// Avatar `by`'s other hand takes up body `b`.
    pub(in crate::world) fn take_beside(&mut self, by: EntityId, b: usize) -> Result<(), String> {
        if !self.other_hand_free(by) {
            return Err("hands full".into());
        }
        let id = self.ids[b];
        if !self.steadiable(b) || self.in_hands(id) {
            return Err("not with one hand".into());
        }
        if self.mass_of(b) > carry::BESIDE.1 {
            return Err("too heavy for one hand".into());
        }
        let i = self.index(by).ok_or("no such avatar")?;
        let load = self.carried(by).and_then(|l| self.index(l));
        let facing = self.carrying.get(&by).ok_or("nothing in hand")?.facing;
        let centre = self.world.bodies[i].structure.position[0];
        let frame = body_frame(character::plumb(&self.world, centre), facing).conjugate();
        let s = &self.world.bodies[b].structure;
        let (at, turn) = (s.position[0], s.orientation[0]);
        self.vice_lets_go(id)?;
        let borne = Borne {
            at: frame * (at - centre),
            going: DVec3::ZERO,
            turn: (frame * turn).normalize(),
        };
        self.steadied.going.remove(&by);
        let held = Steadied::new(id, (at, turn), self.mass_of(b), u64::MAX, Some(borne));
        self.steadied.held.insert(by, held);
        // (It passes the body, and what the other hand has: what they do to one another is the
        // blow's, not a rubbing of their shapes.)
        for other in [Some(i), load].into_iter().flatten() {
            self.world.let_pass(other, b);
        }
        self.changed.push(by);
        self.changes_hands(id);
        self.items.changed.insert(by);
        Ok(())
    }

    /// Who has `id` in the other hand, as it comes to pieces: that hand is free then, for the
    /// piece it is closed on (`solids/commit.rs`).
    pub(super) fn parted_beside(&mut self, id: EntityId) -> Option<EntityId> {
        let held = &mut self.steadied.held;
        let (&by, _) = (held.iter()).find(|(_, s)| s.thing == id && s.borne.is_some())?;
        held.remove(&by);
        self.beside_lets_go(by, id);
        Some(by)
    }

    /// Avatar `by`'s other hand no longer holds `thing` up.
    pub(super) fn beside_lets_go(&mut self, by: EntityId, thing: EntityId) {
        self.part((by, thing));
        if let Some(load) = self.carried(by) {
            self.part((load, thing));
        }
        self.changed.push(by);
        if self.index(thing).is_some() {
            self.changes_hands(thing);
        }
        self.items.changed.insert(by);
    }

    /// Before the step: what avatar `by`'s other hand holds up, brought to its place before the
    /// body; false if the hand has it no more.
    pub(super) fn bear_beside(&mut self, by: EntityId, held: &mut Steadied) -> bool {
        let (Some(i), Some(b), Some(mut borne)) =
            (self.index(by), self.index(held.thing), held.borne)
        else {
            return false;
        };
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return false;
        }
        let Some(facing) = self.carrying.get(&by).map(|c| c.facing) else {
            // It is all the hands have now: they hold it as they hold any one thing.
            self.steadied.held.remove(&by);
            self.beside_lets_go(by, held.thing);
            let at = self.world.bodies[b].structure.position[0];
            let _ = self.take_hold(by, (b, 0), at);
            return false;
        };
        let body = &self.world.bodies[i].structure;
        let (centre, goes) = (body.position[0], body.velocity[0]);
        let up = character::plumb(&self.world, centre);
        let frame = body_frame(up, facing);
        let place = frame.conjugate() * (reach::shoulders(centre, up) - centre) + PLACE;
        // Critically damped to its place, exactly over the step.
        let (off, e) = (borne.at - place, det::exp(-COMES * DT));
        let c = borne.going + off * COMES;
        borne.at = place + (off + c * DT) * e;
        borne.going = (borne.going - c * (COMES * DT)) * e;
        held.borne = Some(borne);
        held.set((
            centre + goes * DT + frame * borne.at,
            (frame * borne.turn).normalize(),
        ));
        (self.world.bodies[b].structure.position[0] - centre - frame * borne.at).length() < TORN
            && self.grips_beside((i, b), held, goes + frame * borne.going)
    }

    /// The free hand's grip on body `b` this step, what it leads to going `going`; the body `i`
    /// bears its last pull back, as what it carries (`hands.rs`).
    pub(super) fn grips_beside(
        &mut self,
        (i, b): (usize, usize),
        held: &Steadied,
        going: DVec3,
    ) -> bool {
        let mass = self.mass_of(b);
        let inertia = self.world.bodies[b].structure.inertia_of(0);
        let moments = [inertia.x_axis.x, inertia.y_axis.y, inertia.z_axis.z];
        let w = 2.0 * std::f64::consts::PI * carry::GRIP_HZ_LIGHT;
        let (turn_stiffness, turn_damping) = Grip::principal_turn(moments, w);
        let (target, turn) = held.place();
        self.world.add_grip(Grip {
            a: (b, 0),
            at_a: DVec3::ZERO,
            target,
            target_velocity: going,
            turn,
            spin: DVec3::ZERO,
            stiffness: mass * w * w,
            damping: 2.0 * mass * w,
            most: 0.5 * carry::STRENGTH,
            turn_stiffness,
            turn_damping,
            most_torque: carry::WRIST,
        });
        let was = self.world.bodies[i].held;
        self.world.bodies[i].wake();
        self.world.bodies[i].held = true;
        self.world.bodies[i].structure.load[0] -= held.pull;
        self.reactions.push(character::Reaction {
            body: i,
            node: 0,
            force: -held.pull,
            torque: DVec3::ZERO,
            held: was,
            mass: None,
        });
        true
    }
}

#[cfg(test)]
#[path = "other_hand_tests.rs"]
mod tests;
