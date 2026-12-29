//! How much of a file's width has room where it lies (ADR-0155).

use super::*;

/// Places along the blade the room beside it is felt at; and what is over the wood it lies on stays
/// this far off (m).
const PLACES: u32 = 7;
const OFF: f64 = 0.05e-3;
/// Less room than this (m) is none: it does not go in.
const LEAST: f64 = 0.3e-3;
/// What stands higher than this over where it lies (m) is a wall to it; what is lower it files.
const WALL: f64 = 2.0e-3;

impl Seat {
    /// Of a file `wide` and `length` long (m), what there is room for beside its line as it comes to
    /// where it lies: the line's middle there and its width; nothing if it does not go in at all.
    /// A wall is not to be cut into from the side. (Its whole width was cut wherever it
    /// lay. In a gap narrower than itself it cut a slit into the teeth to either side, level with the
    /// floor, and from the next gap the rest of it; the user, 2026-12-29.)
    pub(super) fn room(&self, solid: &SolidBody, wide: f64, length: f64) -> Option<(DVec3, f64)> {
        let (lo, hi) = solid.bounds()?;
        let middle = ((lo + hi) * 0.5 - self.on).dot(self.along);
        let half = ((hi - lo) * 0.5).dot(self.along.abs());
        let from = (middle - half).max(-0.5 * length);
        let long = (middle + half).min(0.5 * length) - from;
        let aside = self.along.cross(self.into);
        let mut free = [0.5 * wide; 2];
        for k in 0..PLACES {
            let off = from + long * (f64::from(k) + 0.5) / f64::from(PLACES);
            let at = self.on + self.along * off - self.into * WALL.min(self.behind);
            for (free, way) in free.iter_mut().zip([-aside, aside]) {
                if let Some(wall) = solid.raycast(at, way, *free + OFF) {
                    *free = (wall.distance - OFF).max(0.0);
                }
            }
        }
        let [left, right] = free;
        let on = self.on + aside * (0.5 * (right - left));
        (left + right > LEAST).then_some((on, left + right))
    }
}
