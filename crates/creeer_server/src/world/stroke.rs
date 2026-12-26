//! A blade drawn back and forth along a line (`Command::Stroke`, ADR-0129): the player's hand
//! lays it, turns it and draws it, and the kerf goes where the blade is, nowhere else. The hand's
//! force over the way it is drawn is the work done; the work buys depth across the whole width
//! under the blade (`sawing_energy`, the powered saw's own law), and once cut the kerf's walls
//! guide the blade.

use super::contact_work::{WorkLay, WorkRay};
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::Stroke;
use creeer_sim::carry;
use creeer_sim::items::ContactProfile;
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::work::{KerfBite, sawing_energy};
use std::collections::BTreeMap;

/// The least a cut goes deeper at once (m): the work of shorter strokes is kept until it pays
/// for this much, and what is left thinner than this breaks away with the last of it.
const BITE: f64 = 0.8e-3;
/// How near its line and how nearly along it a blade laid down again falls into its kerf (m;
/// the sine of the angle between them).
const FALLS_IN: f64 = 3e-3;
const TURNED: f64 = 0.06;
/// Places along the blade its height on the wood is felt at.
const FELT: i32 = 6;
/// How far before and behind the blade it is looked for (m).
const LOOKED: f64 = 0.45;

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

pub(super) type Seats = BTreeMap<EntityId, Seat>;

/// The wood under a blade laid on `solid` through `on` along `along`: how deep into it (m along
/// `into` from the origin) its highest place is, the lowest under it, and there across the
/// blade's line its two ends (m along `along` from `on`).
fn under(solid: &SolidBody, on: DVec3, into: DVec3, along: DVec3, length: f64) -> Option<[f64; 4]> {
    let from = |k: i32| on + along * (0.5 * length * f64::from(k) / f64::from(FELT));
    let (mut top, mut low) = (f64::MAX, f64::MIN);
    for k in -FELT..=FELT {
        let p = from(k);
        if let Some(hit) = solid.raycast(p - into * LOOKED, into, 2.0 * LOOKED) {
            top = top.min(hit.point.dot(into));
            if let Some(under) = solid.raycast(p + into * LOOKED, -into, 2.0 * LOOKED) {
                low = low.max(under.point.dot(into));
            }
        }
    }
    if top > low {
        return None;
    }
    // Just under the highest place, from both sides.
    let at = on + into * (top + 2e-4 - on.dot(into));
    let ends = [1.0, -1.0].map(|s| {
        let hit = solid.raycast(at + along * (s * 0.5 * length), -along * s, length);
        hit.map(|h| (h.point - on).dot(along))
    });
    let [Some(a), Some(b)] = ends else {
        return None;
    };
    Some([top, low, b, a])
}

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
        let (kerf, pitch, length) = match locked.profile {
            ContactProfile::Toothed {
                kerf,
                pitch,
                length,
                ..
            } => (kerf, pitch, length),
            ContactProfile::Wedge(edge) => {
                self.pare(by, (body, stroke), &locked, &edge, (into, along));
                return Ok(());
            }
            _ => return Ok(()),
        };
        let Some((solid, piece, pos, turn, _)) = self.aim_hit(body, at, into) else {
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
        let before = self.strokes.remove(&by).filter(|was| {
            let across = was.along.cross(was.into);
            was.tool == seat.tool
                && was.piece == piece
                && (seat.on - was.on).dot(across).abs() < FALLS_IN
                && seat.along.dot(across).abs() < TURNED
                && seat.into.dot(was.into) > 1.0 - TURNED
        });
        let mut since = 1;
        if let Some(was) = before {
            since = self.tick.saturating_sub(was.tick).clamp(1, 30);
            (seat.on, seat.into, seat.along) = (was.on, was.into, was.along);
            seat.owed = was.owed;
        }
        // (No faster than a hand goes, however much is told.)
        #[allow(clippy::cast_precision_loss)] // a few ticks
        let most = carry::HAND_SPEED * DT * (since as f64 + 4.0);
        seat.owed += carry::DRAWN_FORCE * stroke.travel.clamp(0.0, most);
        self.cut_down(
            by,
            body,
            (pos, turn),
            &solid,
            seat,
            (kerf, pitch, length),
            &law,
        );
        Ok(())
    }

    /// The kerf as much deeper as the work done at `seat` pays for.
    #[allow(clippy::too_many_arguments)]
    fn cut_down(
        &mut self,
        by: EntityId,
        body: EntityId,
        (pos, turn): (DVec3, creeer_math::glam::DQuat),
        solid: &SolidBody,
        mut seat: Seat,
        (kerf, pitch, length): (f64, f64, f64),
        law: &creeer_materials::MatterLaw,
    ) {
        let Some([top, low, a, b]) = under(solid, seat.on, seat.into, seat.along, length) else {
            return;
        };
        let per_metre = sawing_energy(solid, law, seat.into, pitch) * kerf * (b - a).max(kerf);
        let left = low - top;
        let depth = (seat.owed / per_metre).min(left);
        if depth < BITE.min(left) {
            self.strokes.insert(by, seat);
            return;
        }
        let through = left - depth < BITE;
        let depth = if through { left + 1e-3 } else { depth };
        let start =
            seat.on + seat.along * (0.5 * (a + b)) + seat.into * (top - seat.on.dot(seat.into));
        let bite = KerfBite {
            start: pos + turn * start,
            into: turn * seat.into,
            axis: turn * seat.along.cross(seat.into),
            depth,
            half_length: 0.5 * (b - a) + 2e-3,
        };
        let Some(locked) = self.lock_head(by) else {
            return;
        };
        let energy = std::mem::take(&mut seat.owed);
        let done = self.work_entity_ray(
            None,
            body,
            bite.start,
            bite.into,
            energy,
            carry::DRAWN_FORCE * DT,
            &locked,
            WorkRay::Drawn(bite),
            Some(turn * seat.along),
            WorkLay::HeapAt(bite.start + turn * seat.along * (a - b)),
        );
        if let Some(done) = done.filter(|d| d.pieces == 1) {
            seat.on -= done.recenter_shift;
            self.strokes.insert(by, seat);
        }
    }
}

#[cfg(test)]
#[path = "stroke_tests.rs"]
mod tests;
