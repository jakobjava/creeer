//! What a straight edge laid on a face lies on (ADR-0137): the wood as it is now, shaved here and
//! hollowed there; and what a push over it takes.

use super::shaved::Shaved;
use super::{SolidBody, SolidHit};
use creeer_math::glam::DVec3;

/// How many places along the edge the wood is felt at.
const PLACES: u32 = 32;
/// How far above and below the face it is looked for (m).
const LOOKS: f64 = 0.01;
/// How square a surface lies to the face (cosine), and how near two planes are the same (m).
const SQUARE: f64 = 1.0 - 1e-9;
const SAME: f64 = 1e-6;

/// The wood under one place of an edge laid on a face: which plane it is part of (m along the
/// normal), and how far below the face's own its surface lies there (m; less than nothing: above).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felt {
    pub plane: f64,
    pub lies: f64,
}

/// From how far over a place its face is looked for (m), the nearest free air first: in a gap the
/// next tooth is a few millimetres off, and from farther a look met that one's back.
const FROM: [f64; 4] = [0.5e-3, 2.0e-3, 6.0e-3, LOOKS];

impl SolidBody {
    /// The face pressed on along `into` at `at`, no farther than `within` (m) from there.
    pub fn face_at(&self, at: DVec3, into: DVec3, within: f64) -> Option<SolidHit> {
        let cells = self.cells();
        let free = |p: DVec3| !super::marks::point_in_any_cell(&cells, p);
        let from =
            (FROM.into_iter().chain([within])).find(|f| *f <= within && free(at - into * *f));
        let from = from.unwrap_or(within);
        self.raycast(at - into * from, into, from + within)
    }

    /// The wood under an edge laid on the face `normal` through `on`, `half` to each side, and how
    /// far apart its places are (m).
    pub fn felt(&self, normal: DVec3, on: DVec3, half: DVec3) -> (Vec<Felt>, f64) {
        let offset = on.dot(normal);
        let places = (0..PLACES).filter_map(|k| {
            let at = on + half * ((2.0 * f64::from(k) + 1.0) / f64::from(PLACES) - 1.0);
            let hit = self.face_at(at, -normal, LOOKS)?;
            if hit.normal.dot(normal) < SQUARE {
                return None;
            }
            let plane = hit.point.dot(normal);
            let lies = offset - plane + self.off_at(hit.point, normal, plane);
            Some(Felt { plane, lies })
        });
        (places.collect(), 2.0 * half.length() / f64::from(PLACES))
    }

    /// The edge goes on over the face facing `normal` as `strip` tells, that deep below the face,
    /// over the wood `felt` under it: off every plane it goes into. Whether it took anything.
    pub fn shave_felt(&mut self, normal: DVec3, strip: Shaved, felt: &[Felt]) -> bool {
        let offset = strip.to.dot(normal);
        let mut planes: Vec<f64> = Vec::new();
        for f in felt.iter().filter(|f| f.lies < strip.depth) {
            if planes.iter().all(|p| (p - f.plane).abs() > SAME) {
                planes.push(f.plane);
            }
        }
        let mut took = false;
        for plane in planes {
            let up = normal * (plane - offset);
            took |= self.shave(Shaved {
                from: strip.from + up,
                to: strip.to + up,
                half: strip.half,
                depth: strip.depth + plane - offset,
            });
        }
        took
    }
}

#[cfg(test)]
#[path = "shaved_edge_tests.rs"]
mod tests;
