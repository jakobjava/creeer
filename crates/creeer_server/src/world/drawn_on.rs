//! A point drawn over the work (`Command::Stroke` with a marking point in hand, ADR-0134): the
//! line is where the point went and nowhere else, up to the wood's own edge. No matter goes: the
//! mark is kept as every mark is (`solid::marks`).

use super::pare::{FLAT, went};
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::Stroke;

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
        if !laid {
            return;
        }
        if let Some(kept) = self.solids.bodies.get_mut(&piece) {
            // (Only how its face looks is new: told as a cut it would wake the bench, ADR-0130.)
            *kept = solid;
            self.changed.push(piece);
        } else {
            self.commit_solid(piece, solid, None);
        }
    }
}

#[cfg(test)]
#[path = "drawn_on_tests.rs"]
mod tests;
