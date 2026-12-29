//! A file drawn over wood (`stroke.rs`, ADR-0158): it is where the hand has it, at the angle the hand
//! has it, and takes what is under the side it is pressed with. Of its width it cuts what it has room
//! for: what stands higher beside it is not cut into from there, but ends the cut.

use super::super::locked_head::LockedHead;
use super::*;
use creeer_sim::solid::bar::column::Pressed;
use creeer_sim::solid::bar::{HAIR, Seen};

/// The least a file goes deeper at once (m): each stroke is to be seen (ADR-0155).
const BITE: f64 = 0.15e-3;
/// The most (m), or what makes a crumb: its teeth hold no more. (In a notch only its corners lie on: the little wood there
/// was paid for 3 mm down in one stroke, and the hand, which had it on nothing then, filed no more.)
const MOST: f64 = 1.0e-3;
/// What stands higher than this over where it lies (m) is a wall to it; what is lower it files.
const WALL: f64 = 2.0e-3;
/// Less room than this (m) is none: it does not go in.
const LEAST: f64 = 1.0e-3;
/// Its wood is no farther under it than this (m): farther there is none where the hand has it. (Its
/// spike off, a file went on into the floor below.)
const GONE: f64 = 3.0e-3;

/// A file's size: how wide the side is that it is pressed with, how thick it is behind that, how far
/// its teeth are apart, and how long it is (m).
#[derive(Clone, Copy)]
struct Size {
    wide: f64,
    thick: f64,
    pitch: f64,
    length: f64,
}

/// A solid, whose it is, and where it is.
type Wood = (SolidBody, EntityId, (DVec3, DQuat));

impl ServerWorld {
    /// The wood told: itself, or the piece of it the file is on.
    fn wood_of(
        &mut self,
        body: EntityId,
        at: DVec3,
        (into, along): (DVec3, DVec3),
        size: Size,
    ) -> Option<Wood> {
        if !self.is_compound(body)
            && let Some(solid) = self.solids.bodies.get(&body)
        {
            return Some((solid.clone(), body, self.piece_world_pose(body)?));
        }
        let aside = along.cross(into) * (0.45 * size.wide);
        let mut places = (0..=FELT).flat_map(|k| {
            let off = along * (0.5 * size.length * f64::from(k) / f64::from(FELT));
            [DVec3::ZERO, aside, -aside].map(|a| [at + a + off, at + a - off])
        });
        places.find_map(|[p, q]| {
            let hit = self
                .aim_hit(body, p, into)
                .or_else(|| self.aim_hit(body, q, into));
            hit.map(|(solid, piece, pos, turn, _)| (solid, piece, (pos, turn)))
        })
    }

    /// Avatar `by` draws the file in hand as `stroke` tells, pressed `into` the wood and running
    /// `along`.
    pub(super) fn files(
        &mut self,
        by: EntityId,
        (body, stroke): (EntityId, &Stroke),
        mut locked: LockedHead,
        (into, along): (DVec3, DVec3),
    ) -> Result<(), String> {
        let Some(size) = self.file_in_hand(by, &locked, stroke.narrow) else {
            return Ok(());
        };
        let at = stroke.target.at;
        let Some((solid, piece, (pos, turn))) = self.wood_of(body, at, (into, along), size) else {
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
        let before = self.strokes.remove(&by).filter(|was| seat.goes_on(was));
        let Some((left, right)) = seat.room(&solid, size) else {
            return Ok(());
        };
        // (Narrower by what a cut leaves be at its sides: that is not to hold it up.)
        let aside = seat.along.cross(seat.into);
        let on = seat.on + aside * (0.5 * (left + right));
        let half = 0.5 * (right - left);
        let face = Pressed {
            on,
            into: seat.into,
            along: seat.along,
            half: (0.5 * size.length, half - HAIR),
        };
        let wood = solid
            .column(&face, size.thick.min(WALL))
            .filter(|w| w.top < GONE);
        let Some(wood) = wood else {
            return Ok(());
        };
        seat.earns(before.as_ref(), stroke.travel);
        let per_volume = sawing_energy(&solid, &law, seat.into, size.pitch);
        let share = half / (half - HAIR);
        let left = wood.low - wood.top;
        let goes = wood.goes(seat.owed / (per_volume * share));
        let most = MOST.max(wood.least());
        let depth = goes.min(most);
        if depth < BITE.min(left) {
            self.strokes.insert(by, seat);
            return Ok(());
        }
        let through = left - depth < BITE;
        let Some((within, (middle, long))) = wood.taken(depth) else {
            return Ok(());
        };
        let paid = (per_volume * share * wood.volume(depth)).min(seat.owed);
        let depth = if through { left + 1e-3 } else { depth };
        let start = on + seat.along * middle + seat.into * wood.top;
        // (The file goes on past the piece: what is built there stops it.)
        let teeth = pos + turn * (start + seat.into * (depth.min(left) - CLEAR));
        let past = self.in_vice(piece) || into.dot(pos.normalize()).abs() < UPRIGHT;
        if past && self.in_the_way((by, piece), teeth, along * long) {
            return Err("something is in the way of the file beside the piece".into());
        }
        let bite = KerfBite {
            start: pos + turn * start,
            into,
            axis: along.cross(into),
            depth,
            half_length: long + 2e-3,
        };
        seat.owed = if goes > most { 0.0 } else { seat.owed - paid };
        if let ContactProfile::Toothed { kerf, .. } = &mut locked.profile {
            *kerf = 2.0 * half;
        }
        let from = within - seat.into * size.thick;
        let met = solid.raycast(from, seat.into, 2.0 * size.thick);
        let met = met.map_or(within, |hit| hit.point);
        let done = self.work_entity_ray(
            None,
            body,
            pos + turn * met,
            into,
            paid,
            carry::DRAWN_FORCE * DT,
            &locked,
            WorkRay::Drawn(bite),
            Some(along),
            WorkLay::HeapAt(bite.start - along * (2.0 * long)),
        );
        if let Some(done) = done.filter(|d| d.pieces == 1) {
            seat.on -= done.recenter_shift;
            self.strokes.insert(by, seat);
        }
        Ok(())
    }

    /// The size of the file in `by`'s hand, pressed with its broad side or, `narrow`, with its edge.
    fn file_in_hand(&self, by: EntityId, locked: &LockedHead, narrow: bool) -> Option<Size> {
        let ContactProfile::Toothed {
            kerf,
            pitch,
            length,
            ..
        } = locked.profile
        else {
            return None;
        };
        let edge = match self.held_item(by) {
            Some(Item::Made(a)) => a.files_on_edge()?,
            _ => return None,
        };
        let (wide, thick) = if narrow { (edge, kerf) } else { (kerf, edge) };
        Some(Size {
            wide,
            thick,
            pitch,
            length,
        })
    }
}

impl Seat {
    /// Of a file's width, from where to where there is room for it where it lies (m aside from its
    /// middle): nothing if it does not go in at all. (Its whole width was cut wherever it lay. In a gap
    /// narrower than itself it cut a slit into the teeth to either side, level with the floor, and from
    /// the next gap the rest of it; the user, 2026-12-29.)
    fn room(&self, solid: &SolidBody, size: Size) -> Option<(f64, f64)> {
        let seen = Seen {
            from: self.on,
            along: self.along,
            x: self.along.cross(self.into),
            y: -self.into,
            ends: (-0.5 * size.length, 0.5 * size.length),
        };
        let (mut left, mut right) = (-0.5 * size.wide, 0.5 * size.wide);
        for wall in solid.outlines(&seen, 0.5 * size.wide + size.thick) {
            let Some((from, to)) = wall.between((WALL, size.thick)) else {
                continue;
            };
            if from > 0.0 {
                right = right.min(from);
            } else if to < 0.0 {
                left = left.max(to);
            } else {
                return None;
            }
        }
        (right - left > LEAST).then_some((left, right))
    }
}
