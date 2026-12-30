//! An edge that lies across all of a piece and is pushed over it (`Command::Stroke`, `narrow`, with a
//! wedge in hand; ADR-0160): it takes one shaving, laid out as it begins (`solid::glide`), as far as
//! the hand has gone. The piece is kept as it was then and cut anew as the edge goes on, so what it
//! leaves is one smooth face, however often it is told.

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::Stroke;
use creeer_sim::carry;
use creeer_sim::items::Edge;
use creeer_sim::solid::bar::Seen;
use creeer_sim::solid::bar::glide::Shaving;
use creeer_sim::solid::peel::{Laid, Peeled};
use creeer_sim::solid::{SolidBody, head_wear};

/// It is cut on every so many ticks, and by no less than this (m).
const EVERY: u64 = 3;
const TELLS: f64 = 0.5e-3;

/// A shaving being taken.
#[derive(Clone, Debug)]
pub(super) struct Peeling {
    /// Where it was begun and which way the edge runs, as it was told.
    told: (DVec3, DVec3),
    piece: EntityId,
    /// The piece as it was then, how it has been moved in its own frame since, and as which revision
    /// it was left.
    was: SolidBody,
    moved: DVec3,
    left: u32,
    seen: Seen,
    shaving: Shaving,
    /// How far the edge has gone, and to where that is done (m); how much is gone (m3).
    far: f64,
    done: f64,
    gone: f64,
    tick: u64,
    /// The piece is another now: no more of this.
    over: bool,
}

impl Peeling {
    /// Whether the hand is farther than it is cut.
    fn is_due(&self) -> bool {
        !self.over && self.far > self.done + TELLS
    }
}

impl ServerWorld {
    /// Avatar `by` pushes the edge in hand on over `body`, as `stroke` tells: set down at its target,
    /// lying `along`, the wood `into` from there, for a shaving `travel` thick; `swept` so far since.
    pub(super) fn peel(
        &mut self,
        by: EntityId,
        (body, stroke): (EntityId, &Stroke),
        locked: &LockedHead,
        edge: &Edge,
        (into, along): (DVec3, DVec3),
    ) {
        let at = stroke.target.at;
        let far = stroke.swept.length();
        if let Some(c) = self.peelings.get_mut(&by).filter(|c| c.told == (at, along)) {
            // (No farther at once than a hand goes, however much is told.)
            #[allow(clippy::cast_precision_loss)] // a few ticks
            let since = (self.tick - c.tick).clamp(1, 30) as f64;
            c.far = far.clamp(c.far, c.far + carry::HAND_SPEED * DT * (since + 4.0));
            c.tick = self.tick;
            return;
        }
        // (What the hand has gone of the last is cut first: pushed on at once, it was left standing.)
        if let Some(mut last) = self.peelings.remove(&by).filter(Peeling::is_due) {
            self.peels_on(by, &mut last);
        }
        let mut begun = || {
            let toward = stroke.swept.try_normalize()?;
            let (was, piece, pos, turn) = self.peeled_of(body, at, into)?;
            let law = self.workpiece_law_solid(&was)?;
            let own = turn.conjugate();
            let half = 0.5 * edge.length;
            let seen = Seen {
                from: own * (at - pos),
                along: own * along,
                x: own * along.cross(into),
                y: own * -into,
                ends: (-half, half),
            };
            let laid = Laid {
                seen,
                edge,
                law: &law,
                friction: self.tool_friction_solid(&locked.material, &was),
                force: carry::PUSHED_FORCE,
            };
            let way = own * toward;
            let way = creeer_math::glam::DVec2::new(way.dot(seen.x), way.dot(seen.y));
            let on = creeer_math::glam::DVec2::ZERO;
            let shaving = was.shaving(&laid, (on, way), stroke.travel)?;
            Some(Peeling {
                told: (at, along),
                piece,
                left: was.revision,
                was,
                moved: DVec3::ZERO,
                seen,
                shaving,
                far: far.min(carry::HAND_SPEED * DT * 4.0),
                done: 0.0,
                gone: 0.0,
                tick: self.tick,
                over: false,
            })
        };
        if let Some(c) = begun() {
            self.peelings.insert(by, c);
        }
    }

    /// The wood told: itself, or the piece of it that is there.
    fn peeled_of(
        &mut self,
        body: EntityId,
        at: DVec3,
        into: DVec3,
    ) -> Option<(SolidBody, EntityId, DVec3, creeer_math::glam::DQuat)> {
        if !self.is_compound(body)
            && let Some(solid) = self.solids.bodies.get(&body)
        {
            let (pos, turn) = self.piece_world_pose(body)?;
            return Some((solid.clone(), body, pos, turn));
        }
        let (solid, piece, pos, turn, _) = self.aim_hit(body, at, into)?;
        Some((solid, piece, pos, turn))
    }

    /// The shavings being taken, as far as the hands have gone.
    pub(super) fn peels(&mut self) {
        let due: Vec<EntityId> = (self.peelings.iter())
            .filter(|(_, c)| c.is_due())
            .map(|(by, _)| *by)
            .collect();
        for by in due {
            if !(self.tick + u64::from(by.0)).is_multiple_of(EVERY) {
                continue;
            }
            if let Some(mut c) = self.peelings.remove(&by) {
                self.peels_on(by, &mut c);
                self.peelings.insert(by, c);
            }
        }
    }

    fn peels_on(&mut self, by: EntityId, c: &mut Peeling) {
        let now = self.solids.bodies.get(&c.piece);
        let Some(revision) = now.map(|s| s.revision).filter(|r| *r == c.left) else {
            c.over = true;
            return;
        };
        let far = c.far - c.done;
        c.done = c.far;
        let cut = Peeled::of(c.seen, &c.shaving, c.far);
        let Some((mut solid, gone)) = c.was.peeled(&cut) else {
            return;
        };
        let density = solid.density;
        let more = (gone - c.gone) * density;
        solid.seen_from(c.moved);
        solid.revision = revision.wrapping_add(1);
        let composition = self.composition_of(&solid);
        // (Cut anew each time from how it was, a crumb may be on it that lay below already.)
        if more > 0.0 {
            self.lay_sawdust(&composition, density, more, c.told.0);
        } else if more < 0.0 && !self.unlay_sawdust(&composition, -more, c.told.0) {
            return;
        }
        c.gone = gone;
        if let Some(locked) = self.lock_head(by)
            && let Some(tool) = locked.entity
        {
            let energy = carry::PUSHED_FORCE * far;
            self.wear_head(tool, head_wear(energy, locked.hardness_pa, 1.0));
        }
        let (pieces, shift) = self.commit_solid_with_shift(c.piece, solid, None);
        c.moved += shift;
        c.over = pieces != 1;
        c.left = (self.solids.bodies.get(&c.piece)).map_or(c.left, |s| s.revision);
    }
}

#[cfg(test)]
#[path = "peel_tests.rs"]
mod tests;
