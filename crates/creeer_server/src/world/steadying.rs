//! The free hand steadies what the other strikes (ADR-0128, decision 7): a person working a
//! small loose thing holds it down with the hand that has no tool, or the first blow sends it
//! off. While an avatar swings at a thing one hand can lie on, within its arms' reach (the body
//! stooped or kneeling to it) and lying there, that hand grips it where it lies: the same grip as
//! any hand's (`hands.rs`), one hand's strength and one wrist's torque at most. A blow stronger
//! than the hand still tears it out; what is heavy hardly needs it; what is out of reach, being
//! fastened by that hand, or hotter than a hand can bear, is not held. Any tool, on anything.

use super::*;
use creeer_math::glam::DQuat;
use creeer_net::entity::Steadied as Told;
use creeer_sim::reach;

/// The largest thing a hand steadies while it is struck (m, about its middle): larger, the hand
/// would lie out of the striking arm's way beyond its own reach.
const SPANNED: f64 = creeer_sim::carry::BESIDE.0;
/// How long the hand stays on it after a swing is over (ticks): the next of a run finds it there.
const STAYS: u64 = 45;
/// Torn this far from where it was held (m), it is out of the hand.
const TORN: f64 = 0.12;
/// How far beyond the arms' reach of what is carried the palm lies on it (m: a hand's length
/// past the wrist): about 0.7 m before the body's middle on the ground, crouched.
const PALM: f64 = 0.10;
/// How far on the hips go kneeling to what is low before the feet (m; the knees on the ground
/// ahead of the toes, a shank's length): about 1.1 m before the body's middle on the ground.
const KNEEL_ON: f64 = 0.4;
/// What moves no faster than this is as good as lying there (m/s): a hand closes on it.
const SLOW: f64 = 0.5;
/// The hottest a hand holds (K: 60 °C, where metal burns skin within seconds, ISO 13732-1).
const BEARABLE_K: f64 = 333.0;

/// A thing held down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Steadied {
    pub(super) thing: EntityId,
    /// Where the hand holds it, how turned, and its mass then (kg: worked, its middle moves).
    at: DVec3,
    turn: DQuat,
    mass: f64,
    /// The tick the hand leaves it.
    until: u64,
    /// What the hand pulled it with over the last step (N): the body bears it back.
    pub(super) pull: DVec3,
    /// Taken up and held before the body (`other_hand.rs`), not where it lies.
    pub(super) borne: Option<super::other_hand::Borne>,
}

impl Steadied {
    /// `thing` held where it is (`at`, `turn`), of `mass`, till tick `until`.
    pub(super) fn new(
        thing: EntityId,
        (at, turn): (DVec3, DQuat),
        mass: f64,
        until: u64,
        borne: Option<super::other_hand::Borne>,
    ) -> Self {
        Self {
            thing,
            at,
            turn,
            mass,
            until,
            pull: DVec3::ZERO,
            borne,
        }
    }

    /// Where the hand holds it, and how turned.
    pub(super) fn place(&self) -> (DVec3, DQuat) {
        (self.at, self.turn)
    }

    /// It is held there now.
    pub(super) fn set(&mut self, (at, turn): (DVec3, DQuat)) {
        (self.at, self.turn) = (at, turn);
    }
}

/// What every avatar's free hand holds down, or goes to: what lies there (its id) at which its
/// first blow has yet to fall, for which it stays scenery (`strike_loose`), until its tick.
#[derive(Debug, Default)]
pub(super) struct Steadying {
    pub(super) held: std::collections::BTreeMap<EntityId, Steadied>,
    pub(super) going: std::collections::BTreeMap<EntityId, (u64, u64)>,
}

impl ServerWorld {
    /// Whether avatar `by` has a hand free to hold a thing down: one holds what it strikes with.
    pub(super) fn hand_free(&self, by: EntityId) -> bool {
        (self.carrying.get(&by)).is_some_and(|c| c.one_hand || c.tool)
            && !self.building.under_way.contains_key(&by)
            && !self.people.get(&by).is_some_and(people::Person::fallen)
    }

    /// Whether avatar `by` can lay a hand on what is at `at`, stooped to it.
    fn hand_reaches(&self, by: EntityId, at: DVec3) -> bool {
        self.index(by).is_some_and(|i| {
            let centre = self.world.bodies[i].structure.position[0];
            let up = character::plumb(&self.world, centre);
            let standing = reach::shoulders(centre, up);
            let from = reach::stooped(standing, up, at);
            // Low down, kneeling on towards it as far as it takes.
            let low = ((standing - at).dot(up) / reach::STOOP_DOWN).clamp(0.0, 1.0);
            let off = at - from;
            let out = off.reject_from(up);
            let on = out.clamp_length_max(KNEEL_ON * low);
            (off - on).length() < reach::ARM + PALM
        })
    }

    /// Avatar `by` has begun to strike what lies at `id` (its middle `at`, `radius` about it): its
    /// free hand goes to it.
    pub(super) fn going_to_steady(&mut self, by: EntityId, id: u64, at: DVec3, radius: f64) {
        if radius < SPANNED && self.other_hand_free(by) && self.hand_reaches(by, at) {
            let until = (self.swings.iter().rev())
                .find(|s| s.striker() == by)
                .map_or(self.tick, super::strikes::Swinging::over);
            self.steadied.going.insert(by, (id, until));
            self.changed.push(by);
        }
    }

    /// Whether avatar `by`'s free hand can hold body `b` where it is; `lying`: it lay there at
    /// rest until now (the blow already on it).
    fn can_steady(&self, by: EntityId, b: usize, lying: bool) -> bool {
        let id = self.ids[b];
        if !self.other_hand_free(by) || self.carried(by) == Some(id) || !self.steadiable(b) {
            return false;
        }
        if self.in_hands(id) || self.steadied.held.values().any(|s| s.thing == id) {
            return false;
        }
        let body = &self.world.bodies[b];
        self.hand_reaches(by, body.structure.position[0])
            && (lying || body.structure.velocity[0].length() < SLOW)
    }

    /// Whether one hand can take hold of body `b` at all: one loose piece, no larger than it lies
    /// on, no hotter than it bears.
    pub(super) fn steadiable(&self, b: usize) -> bool {
        let (id, body) = (self.ids[b], &self.world.bodies[b]);
        let single = body.structure.node_count() == 1 && !body.structure.held_fast(0);
        if !single || self.players[b].is_some() {
            return false;
        }
        let radius = (body.shapes.iter())
            .map(|(_, s)| s.bounding_radius())
            .fold(0.0, f64::max);
        let hot = (self.solids.bodies.get(&id)).is_some_and(|s| s.heat.surface_k > BEARABLE_K);
        radius <= SPANNED && !hot
    }

    /// Avatar `by`'s free hand comes to (or stays on) body `id`, struck by a swing over at tick `over`.
    pub(super) fn steady(&mut self, by: EntityId, id: EntityId, over: u64, lying: bool) {
        let until = over + STAYS;
        self.steadied.going.remove(&by);
        if let Some(s) = self.steadied.held.get_mut(&by).filter(|s| s.thing == id) {
            s.until = s.until.max(until);
            return;
        }
        // (What the other hand holds up it does not let go of to steady something else.)
        if (self.steadied.held.get(&by)).is_some_and(|s| s.borne.is_some()) {
            return;
        }
        self.steadied.held.remove(&by);
        let Some(b) = self.index(id).filter(|&b| self.can_steady(by, b, lying)) else {
            return;
        };
        let s = &self.world.bodies[b].structure;
        let place = (s.position[0], s.orientation[0]);
        let held = Steadied::new(id, place, self.mass_of(b), until, None);
        self.steadied.held.insert(by, held);
        self.changed.push(by);
    }

    /// Before the step: the hands on what is struck, or about to be.
    pub(super) fn steady_before(&mut self) {
        let aimed: Vec<(EntityId, EntityId, u64)> = (self.swings.iter())
            .filter_map(|s| s.on_body().map(|(id, over)| (s.striker(), id, over)))
            .collect();
        for (by, id, over) in aimed {
            self.steady(by, id, over, false);
        }
        let tick = self.tick;
        let gone: Vec<EntityId> = (self.steadied.going.iter())
            .filter(|(_, (_, until))| tick > *until)
            .map(|(by, _)| *by)
            .collect();
        for by in gone {
            self.steadied.going.remove(&by);
            self.changed.push(by);
        }
        let hands: Vec<EntityId> = self.steadied.held.keys().copied().collect();
        for by in hands {
            self.steady_what_is_left(by);
            if !self.steady_step(by) {
                let left = self.steadied.held.remove(&by);
                self.changed.push(by);
                if let Some(s) = left.filter(|s| s.borne.is_some()) {
                    self.beside_lets_go(by, s.thing);
                }
            }
        }
    }

    /// Broken by the blow, what avatar `by`'s hand held is no more: the hand is on the largest
    /// piece of it now (left with none, a flake split in two flew off at 4 m/s).
    fn steady_what_is_left(&mut self, by: EntityId) {
        let Some(held) = self.steadied.held.get(&by).copied() else {
            return;
        };
        if self.index(held.thing).is_some() {
            return;
        }
        self.steadied.held.remove(&by);
        let piece = (0..self.ids.len())
            .filter(|&b| {
                let s = &self.world.bodies[b].structure;
                s.node_count() == 1 && (s.position[0] - held.at).length() < TORN
            })
            .filter(|&b| self.mass_of(b) <= held.mass && self.can_steady(by, b, true))
            .max_by(|&a, &b| self.mass_of(a).total_cmp(&self.mass_of(b)));
        if let Some(b) = piece.filter(|_| held.borne.is_some()) {
            let _ = self.take_beside(by, b);
        } else if let Some(b) = piece {
            self.steady(by, self.ids[b], held.until.saturating_sub(STAYS), true);
        }
    }

    /// Avatar `by`'s hand on its thing this step; false if it leaves it.
    fn steady_step(&mut self, by: EntityId) -> bool {
        let Some(mut held) = self.steadied.held.get(&by).copied() else {
            return false;
        };
        if held.borne.is_some() {
            let has = self.bear_beside(by, &mut held);
            if has {
                self.steadied.held.insert(by, held);
            }
            return has;
        }
        let (Some(i), Some(b)) = (self.index(by), self.index(held.thing)) else {
            return false;
        };
        if !self.hand_free(by) || self.tick > held.until || self.in_hands(held.thing) {
            return false;
        }
        let mass = self.mass_of(b);
        let s = &self.world.bodies[b].structure;
        #[allow(clippy::float_cmp)] // the same body unworked has the very same mass
        if mass != held.mass {
            // Worked: its middle is elsewhere now, the hand where it was.
            (held.at, held.mass) = (s.position[0], mass);
        }
        if (s.position[0] - held.at).length() > TORN {
            return false;
        }
        self.grips_beside((i, b), &held, DVec3::ZERO);
        self.steadied.held.insert(by, held);
        true
    }

    /// After the step, the grips still on: what each hand pulled with.
    pub(super) fn steady_after(&mut self) {
        let hands: Vec<(EntityId, EntityId)> = (self.steadied.held.iter())
            .map(|(by, s)| (*by, s.thing))
            .collect();
        for (by, thing) in hands {
            let pull = self.index(thing).and_then(|b| {
                let grip = self.world.grips().iter().find(|g| g.a.0 == b)?;
                Some(grip.pull(&self.world).0)
            });
            if let Some(s) = self.steadied.held.get_mut(&by) {
                s.pull = pull.unwrap_or(DVec3::ZERO);
            }
        }
    }

    /// What avatar `by`'s free hand holds down, or goes to, if anything.
    pub fn steadies(&self, by: EntityId) -> Option<Told> {
        let held = (self.steadied.held.get(&by)).map(|s| match s.borne {
            Some(_) => Told::Held(s.thing),
            None => Told::Body(s.thing),
        });
        held.or_else(|| self.steadied.going.get(&by).map(|(id, _)| Told::Lying(*id)))
    }
}

#[cfg(test)]
#[path = "steadying_tests.rs"]
mod tests;
