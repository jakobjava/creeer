//! A blade drawn back and forth along a line (`Command::Stroke`, ADR-0129): the player's hand
//! lays it, turns it and draws it, and the kerf goes where the blade is, nowhere else. The hand's
//! force over the way it is drawn is the work done; the work buys depth across the whole width
//! under the blade (`sawing_energy`, the powered saw's own law), and once cut the kerf's walls
//! guide the blade.

use super::contact_work::{WorkLay, WorkRay};
use super::*;
use creeer_math::glam::DQuat;
use creeer_math::glam::DVec3;
use creeer_net::message::Stroke;
use creeer_sim::carry;
use creeer_sim::items::{ContactProfile, Item};
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::work::{KerfBite, sawing_energy};
use std::collections::BTreeMap;

/// The least a cut goes deeper at once (m): the work of shorter strokes is kept until it pays
/// for this much, and what is left thinner than this breaks away with the last of it.
const BITE: f64 = 0.4e-3;
/// How near its line and how nearly the same way a blade is in its kerf still (m; the sine of the
/// angle between them): drawn on, its walls guide a hand that shakes; set down again, it has only the
/// play a blade has there. (Set down up to 3 mm beside it and 20 degrees leant from it the old cut
/// went on, the blade in full view on the wood beside it: 49 mm deeper in eight strokes; the user,
/// 2026-12-30.)
const GUIDED: (f64, f64) = (3e-3, 0.06);
const SET_DOWN: (f64, f64) = (0.5e-3, 0.009);
/// Drawn again within this many ticks it was not lifted out in between (a fifth of a second).
const DRAWN_ON: u64 = 12;
/// Places along the blade the wood under it is felt at.
const FELT: u32 = 24;
/// How far before and behind the blade it is looked for (m).
const LOOKED: f64 = 0.45;

/// A blade that cuts what stands in a vice, or an upright edge, goes on past it over the bench so
/// far at the least (m), and is stopped by what is there; and how far off the piece and the cut's floor that is looked for (m).
const UPRIGHT: f64 = 0.5;
const BESIDE: f64 = 0.15;
const CLEAR: f64 = 1.0e-3;

/// Where one's blade is seated in what it cuts (`piece`'s own frame), and the work done there
/// that has not cut yet (J).
#[derive(Clone, Debug)]
pub(super) struct Seat {
    tool: Option<EntityId>,
    piece: EntityId,
    on: DVec3,
    into: DVec3,
    along: DVec3,
    owed: f64,
    tick: u64,
}

impl Seat {
    /// Whether this is where the blade was, or so nearly that it is in its kerf still.
    fn goes_on(&self, was: &Self) -> bool {
        let across = was.along.cross(was.into);
        let (aside, turned) = if self.tick.saturating_sub(was.tick) <= DRAWN_ON {
            GUIDED
        } else {
            SET_DOWN
        };
        was.tool == self.tool
            && was.piece == self.piece
            && (self.on - was.on).dot(across).abs() < aside
            && self.along.dot(across).abs() < turned
            && self.into.dot(was.into) > 0.0
            && self.into.dot(across).abs() < turned
    }

    /// The work done since `was`, the blade drawn `travel`. (No faster than a hand goes, however much
    /// is told.)
    fn earns(&mut self, was: Option<&Self>, travel: f64) {
        let since = was.map_or(1, |was| self.tick.saturating_sub(was.tick).clamp(1, 30));
        #[allow(clippy::cast_precision_loss)] // a few ticks
        let most = carry::HAND_SPEED * DT * (since as f64 + 4.0);
        let owed = was.map_or(0.0, |was| was.owed);
        self.owed = owed + carry::DRAWN_FORCE * travel.clamp(0.0, most);
    }
}

pub(super) type Seats = BTreeMap<EntityId, Seat>;

impl ServerWorld {
    /// Avatar `by` draws the blade in hand as `stroke` tells.
    ///
    /// # Errors
    /// If it is out of reach, or no stroke.
    pub(super) fn stroke(&mut self, by: EntityId, stroke: &Stroke) -> Result<(), String> {
        let at = stroke.target.at;
        let (Some(into), Some(way)) = (stroke.into.try_normalize(), stroke.along.try_normalize())
        else {
            return Err("a point that is not finite".into());
        };
        let along = way.reject_from(into).normalize_or_zero();
        let told = at.is_finite() && stroke.travel.is_finite() && stroke.swept.is_finite();
        if !told || along == DVec3::ZERO {
            return Err("a point that is not finite".into());
        }
        let body = stroke.target.body.ok_or("nothing there")?;
        let i = self.index(by).ok_or("no such avatar")?;
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        if !creeer_sim::reach::within(centre, up, at) {
            return Err("beyond reach".into());
        }
        // (What is built in is worked by blows still: `drag.rs`.)
        if self.building.built.contains_key(&body) {
            return Ok(());
        }
        if self.carried(by).is_none() {
            return self.rub((body, stroke), into);
        }
        let locked = self.lock_head(by).ok_or("no tool in hand")?;
        if let Some(style) = locked.mark_style {
            self.draw_on((body, stroke), into, style);
            return Ok(());
        }
        if locked.profile.files().is_some() {
            return self.files(by, (body, stroke), locked, (into, along));
        }
        let (kerf, pitch, length) = match locked.profile {
            ContactProfile::Toothed {
                kerf,
                pitch,
                length,
                ..
            } => (kerf, pitch, length),
            ContactProfile::Wedge(edge) if stroke.narrow => {
                self.peel(by, (body, stroke), &locked, &edge, (into, along));
                return Ok(());
            }
            ContactProfile::Wedge(edge) => {
                self.pare(by, (body, stroke), &locked, &edge, (into, along));
                return Ok(());
            }
            ContactProfile::Auger { .. } => {
                self.bore(by, (body, stroke), &locked, into);
                return Ok(());
            }
            ContactProfile::Blunt { .. } => return Ok(()),
        };
        // (Its middle may be off the wood and the rest of it on.)
        let mut places = (0..=FELT).flat_map(|k| {
            let off = along * (0.5 * length * f64::from(k) / f64::from(FELT));
            [at + off, at - off]
        });
        let Some((solid, piece, pos, turn, _)) = places.find_map(|p| self.aim_hit(body, p, into))
        else {
            return Ok(());
        };
        let Some(law) = self.workpiece_law_solid(&solid) else {
            return Ok(());
        };
        let own = turn.conjugate();
        let mut seat = Seat {
            tool: locked.entity,
            piece,
            on: own * (at - pos),
            into: own * into,
            along: own * along,
            owed: 0.0,
            tick: self.tick,
        };
        // Laid by its kerf, the blade is in it.
        let before = self.strokes.remove(&by).filter(|was| seat.goes_on(was));
        if let Some(was) = &before {
            (seat.on, seat.into, seat.along) = (was.on, was.into, was.along);
        }
        seat.earns(before.as_ref(), stroke.travel);
        self.cut_down(
            by,
            body,
            (pos, turn),
            &solid,
            seat,
            (kerf, pitch, length),
            &law,
        )
    }

    /// The kerf as much deeper as the work done at `seat` pays for.
    #[allow(clippy::too_many_arguments)]
    fn cut_down(
        &mut self,
        by: EntityId,
        body: EntityId,
        (pos, turn): (DVec3, DQuat),
        solid: &SolidBody,
        mut seat: Seat,
        (kerf, pitch, length): (f64, f64, f64),
        law: &creeer_materials::MatterLaw,
    ) -> Result<(), String> {
        let Some(locked) = self.lock_head(by) else {
            return Ok(());
        };
        let on = seat.on;
        let Some(wood) = under(solid, (on, seat.into, seat.along), length) else {
            return Ok(());
        };
        let per_area = sawing_energy(solid, law, seat.into, pitch) * kerf;
        let (top, left) = (wood.tops[0], wood.low - wood.tops[0]);
        let depth = wood.goes(seat.owed / per_area).min(left);
        if depth < BITE.min(left) {
            self.strokes.insert(by, seat);
            return Ok(());
        }
        let through = left - depth < BITE;
        let paid = (per_area * wood.area(depth)).min(seat.owed);
        let depth = if through { left + 1e-3 } else { depth };
        let start = on + seat.along * wood.middle + seat.into * (top - on.dot(seat.into));
        // (The blade goes on past the piece: what is built there stops it.)
        let teeth = pos + turn * (start + seat.into * (depth.min(left) - CLEAR));
        let past =
            self.in_vice(seat.piece) || (turn * seat.into).dot(pos.normalize()).abs() < UPRIGHT;
        if past && self.in_the_way((by, seat.piece), teeth, turn * seat.along * wood.half) {
            return Err("something is in the way of the blade beside the piece".into());
        }
        // (Laid slantwise, one side of it meets the wood higher up than its middle does. As much less
        // is on its other side: what it costs is the same.)
        let aside = seat.along.cross(seat.into);
        let rise = lip(solid, (start, seat.into, aside * (0.48 * kerf)));
        let bite = KerfBite {
            start: pos + turn * (start - seat.into * rise),
            into: turn * seat.into,
            axis: turn * aside,
            depth: depth + rise,
            half_length: wood.half + 2e-3,
        };
        seat.owed -= paid;
        let done = self.work_entity_ray(
            None,
            body,
            bite.start,
            bite.into,
            paid,
            carry::DRAWN_FORCE * DT,
            &locked,
            WorkRay::Drawn(bite),
            Some(turn * seat.along),
            WorkLay::HeapAt(bite.start + turn * seat.along * (-2.0 * wood.half)),
        );
        if let Some(done) = done.filter(|d| d.pieces == 1) {
            seat.on -= done.recenter_shift;
            self.strokes.insert(by, seat);
        }
        Ok(())
    }

    /// Whether something stands or lies beside a piece where the blade that cuts it goes on past
    /// it: its teeth in the middle of the piece at `teeth`, which goes `half` to either side.
    fn in_the_way(&self, (by, piece): (EntityId, EntityId), teeth: DVec3, half: DVec3) -> bool {
        let own = [Some(by), Some(piece), self.carried(by)];
        [half, -half].into_iter().any(|half| {
            // (From within the piece: a jaw is right at its face.)
            let way = half.normalize_or_zero();
            let mut gone = 0.0;
            while gone < half.length() + BESIDE {
                let left = half.length() + BESIDE - gone;
                let Some(hit) = self
                    .world
                    .ray(teeth + way * gone, way, left, self.index(by))
                else {
                    return false;
                };
                let body = hit.body.and_then(|(i, _)| self.ids().get(i).copied());
                if !own.contains(&body) {
                    return true;
                }
                gone += hit.distance + CLEAR;
            }
            false
        })
    }
}

#[path = "stroke_file.rs"]
mod file;
#[path = "stroke_under.rs"]
mod under;
use under::{lip, under};

#[cfg(test)]
#[path = "file_tests.rs"]
mod file_tests;
#[cfg(test)]
#[path = "stroke_tests.rs"]
mod tests;
