//! An edge pushed over the work (`Command::Stroke` with a wedge in hand, ADR-0130, ADR-0137): it
//! rides on what stands highest under it and takes a shaving as thick as the hand's push can
//! part there (`solid::work::Bite`), where it went and nowhere else. It never wedges the wood apart, as a blow does. (That it is pushed the way
//! it faces, and slides when pulled back, is the client's to tell: `work_view.rs`.)

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Stroke;
use creeer_sim::carry;
use creeer_sim::items::Edge;
use creeer_sim::solid::work::Bite;
use creeer_sim::solid::{Felt, Shaved, SolidBody, SolidHit, head_wear};

/// How squarely an edge lies on the face it is pushed over (the cosine between them).
pub(super) const FLAT: f64 = 0.98;
/// The least of the way it goes that is across the edge: under it, it slides along itself.
const ACROSS: f64 = 0.2;

/// The ticks without another part of it after which a push is over.
const ENDS: u64 = 8;

/// The face one last pushed an edge over (its normal in the piece), where to and when.
#[derive(Clone, Debug)]
pub(super) struct Pared {
    piece: EntityId,
    normal: DVec3,
    at: DVec3,
    tick: u64,
}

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
    ) {
        let at = stroke.target.at;
        let swept = went(stroke, into);
        let sideways = swept.dot(along);
        let forward = (swept - along * sideways).length();
        if forward <= ACROSS * swept.length() || forward <= 0.0 {
            return;
        }
        let Some((mut solid, piece, pos, turn, hit)) = self.gone_over(body, (at, swept), into)
        else {
            return;
        };
        let Some(law) = self.workpiece_law_solid(&solid) else {
            return;
        };
        let own = turn.conjugate();
        let (on, normal) = (own * (at - pos), hit.normal);
        if normal.dot(own * into) > -FLAT {
            return;
        }
        // Where it lies on the face itself.
        let on = on + normal * (hit.point - on).dot(normal);
        let half = (own * along).reject_from(normal).normalize_or_zero() * (0.5 * edge.length);
        let way = (own * swept).reject_from(normal);
        // (Where on its way the most of it has wood under it; not where it came from: that is what
        // it has just cut.)
        // Of those as good the one that lies neither highest nor lowest: its tip a hair up on the
        // ledge where the last push ended, a whole part of a push went over the wood in the air.
        let mut places: Vec<_> = ([0.0, 0.5, 0.9].into_iter())
            .map(|back| solid.felt(normal, on - way * back, half))
            .filter(|(here, _)| !here.is_empty())
            .collect();
        let most = places.iter().map(|(here, _)| here.len()).max().unwrap_or(0);
        places.retain(|(here, _)| here.len() == most);
        let lies = |(here, _): &(Vec<Felt>, f64)| here.iter().map(|f| f.lies).sum::<f64>();
        places.sort_by(|a, b| lies(a).total_cmp(&lies(b)));
        if places.is_empty() {
            return;
        }
        let (felt, apart) = places.swap_remove((places.len() - 1) / 2);
        let friction = self.tool_friction_solid(&locked.material, &solid);
        let (push, slice) = (carry::PUSHED_FORCE, sideways / forward);
        let mut lies: Vec<f64> = felt.iter().map(|f| f.lies).collect();
        let Some(goes) = Bite::of(&solid, &law, edge, normal, push, slice, friction)
            .and_then(|bite| bite.goes(&mut lies, apart))
        else {
            self.note(
                by,
                "too much edge at once: turn the blade to bite less".into(),
            );
            return;
        };
        // Come over the wood's edge it is in at once; from on the wood it goes down into it.
        let from = on - way;
        let was = solid.went_to(from).or_else(|| {
            let (before, _) = solid.felt(normal, from, half);
            before.iter().map(|f| f.lies).min_by(f64::total_cmp)
        });
        let depth = was.map_or(goes, |was| {
            goes.min(was.max(lies[0]) + Bite::dives(forward))
        });
        let strip = Shaved {
            from,
            to: on,
            half,
            depth,
        };
        if !solid.shave_felt(normal, strip, &felt) {
            return;
        }
        let begun = solid
            .shaved
            .last()
            .is_some_and(|s| (s.from - from).length() < 1e-9);
        let mut gone = solid.settle_shaved(normal, on);
        if begun && gone <= 0.0 {
            gone = solid.hollow_shaved(normal, on);
        }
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
        let own = Pared {
            piece,
            normal,
            at,
            tick: self.tick,
        };
        self.pared.insert(by, own);
    }

    /// What a push took off a narrow face is gone once it is over.
    pub(super) fn pares_off(&mut self) {
        let over: Vec<EntityId> = (self.pared.iter())
            .filter(|(_, p)| self.tick > p.tick + ENDS)
            .map(|(by, _)| *by)
            .collect();
        for by in over {
            let Some(p) = self.pared.remove(&by) else {
                continue;
            };
            // (By its face, not by where it ended: that is mostly past the end of the wood.)
            let Some(mut solid) = self.solids.bodies.get(&p.piece).cloned() else {
                continue;
            };
            let gone = solid.pared(p.normal);
            if gone > 0.0 {
                let (composition, density) = (self.composition_of(&solid), solid.density);
                self.lay_sawdust(&composition, density, gone * density, p.at);
                self.commit_solid(p.piece, solid, None);
            }
        }
    }

    /// The face of `body` an edge or a point pressed `into` it went over, `swept` to `at`, found
    /// wherever on its way there is wood: a push ends beyond the work's edge, and what it did up
    /// to there is done.
    pub(super) fn gone_over(
        &mut self,
        body: EntityId,
        (at, swept): (DVec3, DVec3),
        into: DVec3,
    ) -> Option<(SolidBody, EntityId, DVec3, DQuat, SolidHit)> {
        [0.02, 0.35, 0.7, 0.98].into_iter().find_map(|back| {
            let on = at - swept * back;
            let (solid, piece, pos, turn, _) = self.aim_hit(body, on, into)?;
            let own = turn.conjugate();
            let hit = solid.face_at(own * (on - pos), own * into, NEAR)?;
            Some((solid, piece, pos, turn, hit))
        })
    }
}

/// How far over a face pressed `into` a stroke went: no farther at once than a hand goes, however
/// much is told.
pub(super) fn went(stroke: &Stroke, into: DVec3) -> DVec3 {
    (stroke.swept.reject_from(into)).clamp_length_max(carry::HAND_SPEED * DT * MOST_TICKS)
}

/// How far from where it is told a face is still the one meant (m).
const NEAR: f64 = 0.03;

/// The ticks one part of a stroke may tell of.
const MOST_TICKS: f64 = 8.0;

#[cfg(test)]
#[path = "pare_side_tests.rs"]
pub(super) mod side_tests;
#[cfg(test)]
#[path = "pare_tests.rs"]
mod tests;
