//! What is in hand knocked or pushed aside against something (`Command::Knock`, ADR-0154): the
//! hand's blow and its push go into what is met, and what stands there too thin for them breaks off
//! where it is weakest (`creeer_sim::solid::work::breaks`). Any tool, any solid with a grain.

use super::*;
use creeer_net::message::Knock;
use creeer_sim::solid::work::{bears, breaks};
use creeer_sim::{carry, strike};

/// How near where it is told the wood is met (m).
const MEETS: f64 = 4e-3;

impl ServerWorld {
    /// Avatar `by` knocks what is in hand against something as `knock` tells.
    ///
    /// # Errors
    /// If it is out of reach, or no knock.
    pub(super) fn knock(&mut self, by: EntityId, knock: &Knock) -> Result<(), String> {
        let at = knock.target.at;
        let way = knock.way.try_normalize();
        let told = at.is_finite() && knock.along.is_finite();
        let Some(way) = way.filter(|_| told && knock.speed.is_finite() && knock.force.is_finite())
        else {
            return Err("a point that is not finite".into());
        };
        let body = knock.target.body.ok_or("nothing there")?;
        let i = self.index(by).ok_or("no such avatar")?;
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        if !creeer_sim::reach::within(centre, up, at) {
            return Err("beyond reach".into());
        }
        if self.carried(by).is_none() {
            return Err("nothing in hand".into());
        }
        let Some((solid, piece, pos, turn, _)) = self.aim_hit(body, at, way) else {
            return Ok(());
        };
        // (No faster and no harder than a hand does, however much is told.)
        let speed = knock.speed.clamp(0.0, carry::HAND_SPEED);
        let push = knock.force.clamp(0.0, carry::ASIDE_FORCE);
        let own = turn.conjugate();
        // (Right there, not on what stands before it that way: in a gap, its other side.)
        let from = own * (at - pos) - own * way * MEETS;
        let Some(hit) = solid.raycast(from, own * way, 2.0 * MEETS) else {
            return Ok(());
        };
        let hit = hit.point;
        // What it is struck with, and what of that it takes: a light thing not held goes with it.
        let Some(index) = self.index(piece) else {
            return Ok(());
        };
        let weighs = self
            .held_item(by)
            .and_then(|t| t.swinging())
            .map_or(0.0, |s| s.mass);
        let hand = carry::KNOCKS_WITH + weighs;
        let mass = self.world.effective_mass(index, 0, at, way);
        let bounces = self.world.bodies[index].restitution;
        let blow = 0.5 * speed * speed / (1.0 / hand + 1.0 / mass);
        let own_way = own * way;
        let law = self.workpiece_law_solid(&solid);
        let broken = law.filter(|_| solid.grain.is_some()).and_then(|law| {
            let bears = bears(&solid, &law, (hit, own_way), own * knock.along);
            breaks(&solid, &law, (hit, own_way), (push, blow, bears))
        });
        let given = strike::impulse(speed, hand, mass, bounces) + push * DT;
        let Some(snap) = broken else {
            self.world.apply_impulse(index, 0, way * given, at);
            return Ok(());
        };
        // (What holds it bears no more than breaks it off.)
        let most = given.min(snap.force * DT);
        self.world.apply_impulse(index, 0, way * most, at);
        let mut broken = solid;
        let gone = broken.apply(snap.cut).removed_volume;
        if gone > 0.0 {
            let (composition, density) = (self.composition_of(&broken), broken.density);
            self.lay_sawdust(&composition, density, gone * density, pos + turn * hit);
        }
        self.commit_solid(piece, broken, None);
        self.note(by, "it breaks off".into());
        Ok(())
    }
}

#[cfg(test)]
#[path = "knock_tests.rs"]
mod tests;
