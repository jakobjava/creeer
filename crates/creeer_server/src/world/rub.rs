//! An empty hand rubbed over a drawing (`Command::Stroke` with nothing in hand, ADR-0148): the
//! lines of a thin sheet, drawn in soft charcoal, come off onto what it lies on, there where the
//! palm presses it down and nowhere else. Any drawn sheet, on any solid.

use super::pare::{FLAT, went};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Stroke;
use creeer_sim::solid::{MARK_COAL, MARK_SMUDGE, Mark, SolidBody};
use std::collections::BTreeMap;

/// How far round its middle a hand laid flat presses, its fingers with it (m).
const PALM: f64 = 0.05;
/// How far under the sheet's lines what it lies on may be (m): its own thickness and a hair.
const PRESSED: f64 = 0.005;

/// Something under the sheet: which, and how it lies.
struct Under {
    piece: EntityId,
    pos: DVec3,
    turn: DQuat,
}

impl ServerWorld {
    /// An empty hand goes over `body` as `stroke` tells, pressing `into` it.
    ///
    /// # Errors
    /// If that is no sheet: a bare hand works nothing else so.
    pub(super) fn rub(
        &mut self,
        (body, stroke): (EntityId, &Stroke),
        into: DVec3,
    ) -> Result<(), String> {
        let (at, swept) = (stroke.target.at, went(stroke, into));
        let Some((sheet, piece, pos, turn, hit)) = self.gone_over(body, (at, swept), into) else {
            return Ok(());
        };
        let own = turn.conjugate();
        if !sheet.is_sheet() {
            return Err("nothing in hand".into());
        }
        if hit.normal.dot(own * into) > -FLAT {
            return Ok(());
        }
        let way = (own * (at - swept - pos), own * (at - pos));
        let lines = sheet.lines_under(way, PALM + PRESSED);
        if lines.is_empty() {
            return Ok(());
        }
        let near = self.under_sheet(piece, at, swept.length() + PALM);
        let mut laid: BTreeMap<EntityId, (SolidBody, usize)> = BTreeMap::new();
        let mut smudged = (sheet.clone(), usize::MAX);
        for line in lines {
            let ends = [line.a, line.b].map(|p| pos + turn * p);
            let Some(under) = self.first_under(&near, ends[0].midpoint(ends[1]), into) else {
                continue;
            };
            let inward = under.turn.conjugate() * into;
            let solid = &self.solids.bodies[&under.piece];
            let on = ends.map(|p| {
                let from = under.turn.conjugate() * (p - under.pos) - inward * PRESSED;
                let hit = solid.raycast(from, inward, 2.0 * PRESSED)?;
                (hit.normal.dot(inward) < -FLAT).then_some(hit.point)
            });
            let [Some(a), Some(b)] = on else { continue };
            // (The hand smudges what it has pressed down: so it is seen what is done.)
            if line.style == MARK_COAL
                && let Some(k) = (smudged.0).lay_traced(Mark {
                    style: MARK_SMUDGE,
                    ..line
                })
            {
                smudged.1 = k.min(smudged.1);
            }
            let style = line.style;
            let (solid, first) = (laid.entry(under.piece))
                .or_insert_with(|| (self.solids.bodies[&under.piece].clone(), usize::MAX));
            if let Some(k) = solid.lay_traced(Mark { a, b, style }) {
                *first = k.min(*first);
            }
        }
        laid.insert(piece, smudged);
        for (piece, (solid, first)) in laid {
            if first != usize::MAX {
                self.marked_anew(piece, solid, first);
            }
        }
        Ok(())
    }

    /// The solids within `far` of `at` but the sheet itself, and what is carried.
    fn under_sheet(&self, sheet: EntityId, at: DVec3, far: f64) -> Vec<Under> {
        (self.solids.bodies.iter())
            .filter(|(id, _)| **id != sheet && !self.in_hands(**id))
            .filter_map(|(id, solid)| {
                let (pos, turn) = self.piece_world_pose(*id)?;
                let (lo, hi) = solid.bounds()?;
                let own = turn.conjugate() * (at - pos);
                let off = own - own.clamp(lo, hi);
                let piece = *id;
                (off.length() <= far).then_some(Under { piece, pos, turn })
            })
            .collect()
    }

    /// The first of `near` met from `at` going `into`.
    fn first_under<'a>(&self, near: &'a [Under], at: DVec3, into: DVec3) -> Option<&'a Under> {
        (near.iter())
            .filter_map(|u| {
                let own = u.turn.conjugate();
                let from = own * (at - into * PRESSED - u.pos);
                let solid = self.solids.bodies.get(&u.piece)?;
                let hit = solid.raycast(from, own * into, 2.0 * PRESSED)?;
                Some((hit.distance, u))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, u)| u)
    }
}

#[cfg(test)]
#[path = "rub_tests.rs"]
mod tests;
