//! A point drawn over the work (`Command::Stroke` with a marking point in hand, ADR-0134): the
//! line is where the point went and nowhere else, up to the wood's own edge. No matter goes: the
//! mark is kept as every mark is (`solid::marks`).

use super::pare::{FLAT, went};
use super::*;
use creeer_math::codec::Writer;
use creeer_math::glam::DVec3;
use creeer_net::message::{Marks, Stroke};
use creeer_sim::solid::SolidBody;

/// Two parts of a line this near are one (in halves of it): the wood between is one piece's
/// cells side by side.
const MEETS: f64 = 1e-6;

impl ServerWorld {
    /// The point in hand, pressed `into` `body`, went as `stroke` tells and left a mark of
    /// `style`; not gone anywhere yet, a dot.
    pub(super) fn draw_on(&mut self, (body, stroke): (EntityId, &Stroke), into: DVec3, style: u8) {
        let (at, swept) = (stroke.target.at, went(stroke, into));
        let Some((mut solid, piece, pos, turn, hit)) = self.gone_over(body, (at, swept), into)
        else {
            return;
        };
        let (own, normal) = (turn.conjugate(), hit.normal);
        if normal.dot(own * into) > -FLAT {
            return;
        }
        // The middle of its way on the face itself, and half of it.
        let half = (own * swept).reject_from(normal) * 0.5;
        let on = own * (at - pos) - half;
        let on = on + normal * (hit.point - on).dot(normal);
        let laid = if half.length() < 1e-9 {
            solid.lay_mark(hit.point, hit.point, style)
        } else {
            let mut parts: Vec<(f64, f64)> = Vec::new();
            for (a, b) in solid.under_line(normal, on, half) {
                match parts.last_mut() {
                    Some(last) if a <= last.1 + MEETS => last.1 = last.1.max(b),
                    _ => parts.push((a, b)),
                }
            }
            parts.into_iter().fold(false, |laid, (a, b)| {
                solid.lay_mark(on + half * a, on + half * b, style) || laid
            })
        };
        if laid {
            // (The last mark may have grown.)
            let kept = self.solids.bodies.get(&piece);
            let from = kept.map_or(0, |s| s.marks.len().saturating_sub(1));
            self.marked_anew(piece, solid, from);
        }
    }

    /// `piece` is `solid` now, its marks new or grown from the `from`th on.
    pub(super) fn marked_anew(&mut self, piece: EntityId, solid: SolidBody, from: usize) {
        if let Some(kept) = self.solids.bodies.get_mut(&piece) {
            // (Only how its face looks is new: told as a cut it would wake the bench, ADR-0130.)
            *kept = solid;
            if self.is_rooted_root(self.compound_root_of(piece)) {
                self.changed.push(piece);
            } else {
                let first = self.solids.marked.entry(piece).or_insert(from);
                *first = from.min(*first);
            }
        } else {
            self.commit_solid(piece, solid, None);
        }
    }

    /// What is new of the lines on each solid since the last send round, and of what body.
    pub fn take_marked(&mut self) -> Vec<(EntityId, Marks)> {
        let marked = std::mem::take(&mut self.solids.marked);
        let told = |(id, from): (EntityId, usize)| {
            let solid = self.solids.bodies.get(&id)?;
            let new = solid.marks.get(from..).unwrap_or_default().to_vec();
            let mut w = Writer::new();
            w.put(&new);
            let marks = Marks {
                entity: id,
                revision: solid.revision,
                from: u16::try_from(from.min(solid.marks.len())).ok()?,
                marks: w.finish(),
            };
            Some((self.compound_root_of(id), marks))
        };
        marked.into_iter().filter_map(told).collect()
    }
}

#[cfg(test)]
#[path = "drawn_on_tests.rs"]
mod tests;
