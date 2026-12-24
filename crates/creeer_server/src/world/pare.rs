//! An edge pushed over the work (`Command::Stroke` with a wedge in hand, ADR-0130): it takes a
//! shaving as thick as the hand's push can part there (`solid::work::shaving`), where it went
//! and nowhere else. It never wedges the wood apart, as a blow does. (That it is pushed the way
//! it faces, and slides when pulled back, is the client's to tell: `work_view.rs`.)

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::Stroke;
use creeer_sim::carry;
use creeer_sim::items::Edge;
use creeer_sim::solid::work::shaving;
use creeer_sim::solid::{Shaved, head_wear};

/// How squarely an edge lies on the face it is pushed over (the cosine between them).
const FLAT: f64 = 0.98;
/// The least of the way it goes that is across the edge: under it, it slides along itself.
const ACROSS: f64 = 0.2;

impl ServerWorld {
    /// Avatar `by` pushes the edge in hand over `body` as `stroke` tells, laid on `into` it and
    /// running `along`.
    pub(super) fn pare(
        &mut self,
        by: EntityId,
        (body, stroke): (EntityId, &Stroke),
        locked: &LockedHead,
        edge: &Edge,
        (into, along): (DVec3, DVec3),
    ) -> Result<(), String> {
        let (at, swept) = (stroke.target.at, stroke.swept);
        if !swept.is_finite() {
            return Err("a point that is not finite".into());
        }
        let i = self.index(by).ok_or("no such avatar")?;
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        if !creeer_sim::reach::within(centre, up, at) {
            return Err("beyond reach".into());
        }
        if self.building.built.contains_key(&body) {
            return Ok(());
        }
        // (No farther at once than a hand goes, however much is told.)
        let swept = swept
            .reject_from(into)
            .clamp_length_max(carry::HAND_SPEED * DT * MOST_TICKS);
        let sideways = swept.dot(along);
        let forward = (swept - along * sideways).length();
        if forward <= ACROSS * swept.length() || forward <= 0.0 {
            return Ok(());
        }
        // (The face it went over, found wherever on its way there is wood: a push ends beyond
        // the work's edge, and what it took up to there is taken.)
        let met = [0.02, 0.35, 0.7, 0.98]
            .into_iter()
            .find_map(|back| self.aim_hit(body, at - swept * back, into));
        let Some((mut solid, piece, pos, turn, hit)) = met else {
            return Ok(());
        };
        let Some(law) = self.workpiece_law_solid(&solid) else {
            return Ok(());
        };
        let own = turn.conjugate();
        let (on, normal) = (own * (at - pos), hit.normal);
        if normal.dot(own * into) > -FLAT {
            return Ok(());
        }
        // Where it lies on the face itself.
        let on = on + normal * (hit.point - on).dot(normal);
        let half = (own * along).reject_from(normal).normalize_or_zero() * (0.5 * edge.length);
        let way = (own * swept).reject_from(normal);
        // (The most of the edge that has wood under it anywhere on its way.)
        let engaged = (0..=4)
            .map(|k| solid.engaged(normal, on - way * (0.25 * f64::from(k)), half))
            .fold(0.0, f64::max);
        let friction = self.tool_friction_solid(&locked.material, &solid);
        let push = (carry::PUSHED_FORCE, engaged);
        let slice = sideways / forward;
        let Some(depth) = shaving(&solid, &law, edge, normal, push, slice, friction) else {
            if engaged > 0.0 {
                self.note(
                    by,
                    "too much edge at once: turn the blade to bite less".into(),
                );
            }
            return Ok(());
        };
        let strip = Shaved {
            from: on - way,
            to: on,
            half,
            depth,
        };
        if !solid.shave(strip) {
            return Ok(());
        }
        let gone = solid.settle_shaved(normal, on);
        if let Some(tool) = locked.entity {
            let energy = carry::PUSHED_FORCE * swept.length();
            self.wear_head(tool, head_wear(energy, locked.hardness_pa, 1.0));
        }
        if gone > 0.0 {
            let (composition, density) = (self.composition_of(&solid), solid.density);
            self.lay_sawdust(&composition, density, gone * density, at);
        }
        if gone > 0.0 || !self.solids.bodies.contains_key(&piece) {
            self.commit_solid(piece, solid, None);
        } else {
            // No matter has gone and nothing has moved: only how its face looks is new. (Told as
            // a cut, every push woke the bench and what lay on it: 26 ms a step.)
            self.solids.bodies.insert(piece, solid);
            self.changed.push(piece);
        }
        Ok(())
    }
}

/// The ticks one part of a stroke may tell of.
const MOST_TICKS: f64 = 8.0;

#[cfg(test)]
#[path = "pare_tests.rs"]
mod tests;
