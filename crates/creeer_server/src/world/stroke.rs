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
use creeer_sim::items::{ContactProfile, Item};
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::work::{KerfBite, sawing_energy};
use std::collections::BTreeMap;

/// The least a cut goes deeper at once (m): the work of shorter strokes is kept until it pays
/// for this much, and what is left thinner than this breaks away with the last of it.
const BITE: f64 = 0.4e-3;
/// A file, wide, goes less deep a stroke: each is to be seen (ADR-0155).
const BITE_FILED: f64 = 0.15e-3;
/// How near its line and how nearly along it a blade laid down again falls into its kerf (m;
/// the sine of the angle between them).
const FALLS_IN: f64 = 3e-3;
const TURNED: f64 = 0.06;
/// Places along the blade the wood under it is felt at.
const FELT: u32 = 24;
/// And, under a file (ADR-0151), across its width.
const ACROSS: u32 = 5;
/// How far before and behind the blade it is looked for (m).
const LOOKED: f64 = 0.45;
/// But a file on a gap's side only from its own back: behind it is the gap's other side (m); a side
/// it is where the way in is farther than 15 degrees from straight down (its cosine; ADR-0155).
const BACK: f64 = 8.0e-3;
const LEVEL: f64 = 0.966;
/// On its edge and within 60 degrees of straight down (the cosine) it is in a corner: its wood is
/// looked for from as far behind it as is free, from so near it on (m).
const STEEP: f64 = 0.5;
const NEAR: f64 = 0.4e-3;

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
    /// A file is on its edge.
    narrow: bool,
    /// How far behind it its wood is looked for (m).
    behind: f64,
}

pub(super) type Seats = BTreeMap<EntityId, Seat>;

/// The wood under a blade, felt all along it.
struct Under {
    /// How deep it lies (m along `into` from the origin), the highest first; and how far apart the
    /// places are (m).
    tops: Vec<f64>,
    apart: f64,
    /// The lowest wood under it, and where the highest is met.
    low: f64,
    high: DVec3,
    /// Where along the blade there is any (m along `along` from `on`), and half as long.
    middle: f64,
    half: f64,
}

/// How far behind a blade that is on `solid` at `on` nothing of that is (m).
fn free_behind(solid: &SolidBody, on: DVec3, into: DVec3) -> f64 {
    let met = solid.raycast(on - into * NEAR, -into, LOOKED);
    met.map_or(LOOKED, |hit| hit.distance.max(BACK))
}

/// The wood under a blade laid on `solid` through `on` along `along`, felt over all its width if it
/// is a file, `wide` (m).
fn under(
    solid: &SolidBody,
    (on, into, along): (DVec3, DVec3, DVec3),
    length: f64,
    wide: Option<f64>,
    behind: f64,
) -> Option<Under> {
    // (Nowhere but by the solid's own box: a blank is a thirtieth of the blade.)
    let (lo, hi) = solid.bounds()?;
    let (centre, size) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    let middle = (centre - on).dot(along);
    let half = size.dot(along.abs());
    let (from, to) = (
        (middle - half).max(-0.5 * length),
        (middle + half).min(0.5 * length),
    );
    let apart = (to - from) / f64::from(FELT);
    if apart <= 0.0 {
        return None;
    }
    let (mut tops, mut low, mut high) = (Vec::new(), f64::MIN, on);
    let (mut first, mut last) = (f64::MAX, f64::MIN);
    let rows = wide.map_or(1, |_| ACROSS);
    let row = |r: u32| (f64::from(r) + 0.5) / f64::from(rows) - 0.5;
    let aside = along.cross(into) * wide.unwrap_or(0.0);
    for (k, r) in (0..FELT).flat_map(|k| (0..rows).map(move |r| (k, r))) {
        let off = from + apart * (f64::from(k) + 0.5);
        let p = on + along * off + aside * row(r);
        if let Some(hit) = solid.raycast(p - into * behind, into, 2.0 * LOOKED) {
            let top = hit.point.dot(into);
            if tops.iter().all(|t| top < *t) {
                high = hit.point;
            }
            tops.push(top);
            (first, last) = (first.min(off), last.max(off));
            if let Some(under) = solid.raycast(p + into * LOOKED, -into, 2.0 * LOOKED) {
                low = low.max(under.point.dot(into));
            }
        }
    }
    tops.sort_by(f64::total_cmp);
    (!tops.is_empty() && low > tops[0]).then_some(Under {
        tops,
        // (Of the whole width each place is one row's share.)
        apart: apart / f64::from(rows),
        low,
        high,
        middle: 0.5 * (first + last),
        half: 0.5 * (last - first + apart),
    })
}

impl Under {
    /// How deep the blade goes below the highest wood for `area` of kerf (m2): what stands high is
    /// sawn first, and every place it comes to costs from there on. (Priced as wide as the highest
    /// was, a ridge under the blade let it drop through all that lay below.)
    fn goes(&self, area: f64) -> f64 {
        let (mut on, mut sum, mut level) = (0.0, 0.0, self.tops[0]);
        for (k, top) in self.tops.iter().enumerate() {
            if k > 0 && *top >= level {
                break;
            }
            on += self.apart;
            sum += self.apart * top;
            level = (area + sum) / on;
        }
        level - self.tops[0]
    }

    /// The kerf's area down to `depth` below the highest wood (m2).
    fn area(&self, depth: f64) -> f64 {
        let level = self.tops[0] + depth;
        let over = self.tops.iter().map(|t| (level - t).max(0.0));
        over.sum::<f64>() * self.apart
    }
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
        let locked = (self.blade_of(by, stroke.narrow)).ok_or("no tool in hand")?;
        if let Some(style) = locked.mark_style {
            self.draw_on((body, stroke), into, style);
            return Ok(());
        }
        let wide = locked.profile.files();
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
            ContactProfile::Auger { .. } => {
                self.bore(by, (body, stroke), &locked, into);
                return Ok(());
            }
            ContactProfile::Blunt { .. } => return Ok(()),
        };
        // (Its middle may be off the wood and the rest of it on; a file's one side of it, too.)
        let aside = along.cross(into) * (0.45 * wide.unwrap_or(0.0));
        let mut places = (0..=FELT).flat_map(|k| {
            let off = along * (0.5 * length * f64::from(k) / f64::from(FELT));
            [DVec3::ZERO, aside, -aside]
                .into_iter()
                .take(if wide.is_some() { 3 } else { 1 })
                .flat_map(move |a| [at + a + off, at + a - off])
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
            narrow: stroke.narrow,
            behind: match wide {
                Some(_) if stroke.narrow && into.dot(up) < -STEEP => {
                    free_behind(&solid, own * (at - pos), own * into)
                }
                Some(_) if into.dot(up) > -LEVEL => BACK,
                _ => LOOKED,
            },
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
            // (A file goes where the hand goes.)
            if wide.is_none() {
                (seat.on, seat.into, seat.along) = (was.on, was.into, was.along);
            }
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
        )
    }

    /// The head in `by`'s hand, a file's turned onto its edge if it is so held.
    fn blade_of(&self, by: EntityId, narrow: bool) -> Option<super::locked_head::LockedHead> {
        let mut locked = self.lock_head(by)?;
        if narrow
            && locked.profile.files().is_some()
            && let Some(Item::Made(a)) = self.held_item(by)
            && let ContactProfile::Toothed { kerf, .. } = &mut locked.profile
        {
            *kerf = a.files_on_edge().unwrap_or(*kerf);
        }
        Some(locked)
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
    ) -> Result<(), String> {
        let lies = (seat.on, seat.into, seat.along);
        let Some(locked) = self.blade_of(by, seat.narrow) else {
            return Ok(());
        };
        let wide = locked.profile.files();
        let Some(wood) = under(solid, lies, length, wide, seat.behind) else {
            return Ok(());
        };
        let per_area = sawing_energy(solid, law, seat.into, pitch) * kerf;
        let (top, left) = (wood.tops[0], wood.low - wood.tops[0]);
        let depth = wood.goes(seat.owed / per_area).min(left);
        let bites = wide.map_or(BITE, |_| BITE_FILED);
        if depth < bites.min(left) {
            self.strokes.insert(by, seat);
            return Ok(());
        }
        let through = left - depth < bites;
        let paid = (per_area * wood.area(depth)).min(seat.owed);
        let depth = if through { left + 1e-3 } else { depth };
        let start = seat.on + seat.along * wood.middle + seat.into * (top - seat.on.dot(seat.into));
        // (The blade goes on past the piece: what is built there stops it.)
        let teeth = pos + turn * (start + seat.into * (depth.min(left) - CLEAR));
        let past =
            self.in_vice(seat.piece) || (turn * seat.into).dot(pos.normalize()).abs() < UPRIGHT;
        if past && self.in_the_way((by, seat.piece), teeth, turn * seat.along * wood.half) {
            return Err("something is in the way of the blade beside the piece".into());
        }
        let bite = KerfBite {
            start: pos + turn * start,
            into: turn * seat.into,
            axis: turn * seat.along.cross(seat.into),
            depth,
            half_length: wood.half + 2e-3,
        };
        seat.owed -= paid;
        // (A file's middle may be over a gap: its wood is where it was felt.)
        let met = wide.map_or(bite.start, |_| pos + turn * wood.high);
        let done = self.work_entity_ray(
            None,
            body,
            met,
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

#[cfg(test)]
#[path = "file_tests.rs"]
mod file_tests;
#[cfg(test)]
#[path = "stroke_tests.rs"]
mod tests;
