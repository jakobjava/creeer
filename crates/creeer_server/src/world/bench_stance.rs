//! The working stance at a measured surface (the dedicated bench view,
//! ADR 00XX): a per-player transient anchor, taken by aiming at a solid's top
//! and pressing Take. It changes no physics state at all — no body is moved,
//! held or constrained; the avatar stays fully physical and every later
//! contact is judged exactly as it would be anywhere else. The stance only
//! tells the client's bench camera where to look from, and itself where its
//! anchor is. Taking it again, or any movement key (which is then processed
//! normally), leaves it.

use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_net::message::{StanceView, Target};
use creeer_physics::world::shape::Shape;
use creeer_sim::bench_top::{BenchTop, bench_top, bench_top_box, bench_top_boxes};

impl ServerWorld {
    /// The stance `by` currently holds, as told to its player.
    pub fn stance_of(&self, by: EntityId) -> Option<StanceView> {
        self.solids
            .stances
            .get(&by)
            .map(|(id, top)| view_of(*id, top))
    }

    /// The stances changed since their players were told.
    pub fn take_stances(&mut self) -> Vec<(EntityId, Option<StanceView>)> {
        std::mem::take(&mut self.solids.stance_notes)
    }

    /// Leaves `by`'s stance, if any (a movement key, or leaving on purpose):
    /// the player is told, and nothing in the physics world changes.
    pub(super) fn clear_stance(&mut self, by: EntityId) {
        if self.solids.stances.remove(&by).is_some() {
            self.solids.stance_notes.push((by, None));
        }
    }

    /// Takes (`on`) or leaves the stance at the surface `target` aims at, as
    /// the player saw it. Taking it needs the aimed solid's top to measure as
    /// a work surface ([`bench_top`], the same predicate the client previews)
    /// and the hands free of any held body — a held tool is fine, it is how
    /// the work gets done. Refused stances leave any current stance unchanged.
    ///
    /// # Errors
    /// Why it was refused, as its player is told it.
    pub(super) fn stance(&mut self, by: EntityId, target: &Target, on: bool) -> Result<(), String> {
        if !on {
            self.clear_stance(by);
            return Ok(());
        }
        // A refusal must correct a client's predicted entry (REVIEW #1): the
        // client raised its bench view on its own measurement, so re-telling
        // the stance as it stands (none, or the one already held) bumps its
        // stance sequence and ends the prediction. Success tells in
        // `take_stance` itself; the refusal path, unchanged otherwise.
        match self.take_stance(by, target) {
            Ok(()) => Ok(()),
            Err(why) => {
                let current = self.stance_of(by);
                self.solids.stance_notes.push((by, current));
                Err(why)
            }
        }
    }

    /// Taking the stance at `target` (see [`Self::stance`]).
    fn take_stance(&mut self, by: EntityId, target: &Target) -> Result<(), String> {
        let i = self.index(by).ok_or("no such avatar")?;
        self.players[i]
            .clone()
            .ok_or("only a player works at a bench")?;
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        if self.carrying.get(&by).is_some_and(|c| !c.tool) {
            return Err("the hands hold a body: put it down first".into());
        }
        let id = target.body.ok_or("nothing there to work at")?;
        let reached = self.reached(by, Some(id), target.at, target.seen)?;
        let idx = self.index(id).ok_or("gone")?;
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        let feet = centre - up * character::heights().0;
        let shoulders = creeer_sim::reach::shoulders(centre, up);
        let (pos, turn) = {
            let s = &self.world.bodies[idx].structure;
            (s.position[0], s.orientation[0])
        };
        let top = if let Some(solid) = self.solids.bodies.get(&id) {
            bench_top(solid, pos, turn, reached.point, feet, shoulders)
        } else if self.world.bodies[idx].structure.element_count() > 0 {
            let boxes = structure_boxes(&self.world.bodies[idx].structure);
            bench_top_boxes(&boxes, reached.point, feet, shoulders)
        } else if let [(0, Shape::Box { half })] = self.world.bodies[idx].shapes.as_slice() {
            bench_top_box(pos, turn, *half, reached.point, feet, shoulders)
        } else {
            let (solid, align) = self.ensure_solid(id).ok_or("not a worked surface there")?;
            let aligned = (turn * align).normalize();
            bench_top(&solid, pos, aligned, reached.point, feet, shoulders)
        }
        .ok_or("not a surface to work at")?;
        self.solids.stances.insert(by, (id, top));
        self.solids.stance_notes.push((by, Some(view_of(id, &top))));
        Ok(())
    }
}

/// World-space oriented boxes for each unbroken rectangular member of `s`
/// (matching the wire `Frame` geometry sent to clients in `replicate.rs`).
fn structure_boxes(s: &creeer_physics::structure::Structure) -> Vec<(DVec3, DQuat, DVec3)> {
    let rects = s.member_boxes();
    s.members()
        .into_iter()
        .zip(rects)
        .filter_map(|((ma, mb, r, broken), rect)| {
            if broken || r <= 0.0 {
                return None;
            }
            let ([hy, hz], y_local) = rect?;
            let wa = s.position[ma];
            let wb = s.position[mb];
            let along = wb - wa;
            let len = along.length();
            if len <= 1e-6 {
                return None;
            }
            let x = along / len;
            let yh = s.orientation[0] * y_local;
            let y = (yh - x * yh.dot(x))
                .try_normalize()
                .unwrap_or_else(|| x.any_orthonormal_vector());
            let rot = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y)));
            Some((0.5 * (wa + wb), rot, DVec3::new(0.5 * len, hy, hz)))
        })
        .collect()
}

/// The wire form of a measured surface.
fn view_of(id: EntityId, top: &BenchTop) -> StanceView {
    StanceView {
        body: id,
        point: top.point,
        up: top.up,
        tangent: top.tangent,
        span_min: top.span_min,
        span_max: top.span_max,
    }
}
