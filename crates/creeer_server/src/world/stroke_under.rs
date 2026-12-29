//! The wood under a blade that is drawn along it (`stroke.rs`), felt from behind.

use super::*;

/// Places across the width of a file that its wood is felt at (ADR-0151).
const ACROSS: u32 = 5;

/// The wood under a blade, felt all along it.
pub(super) struct Under {
    /// How deep it lies (m along `into` from the origin), the highest first; and how far apart the
    /// places are (m).
    pub(super) tops: Vec<f64>,
    apart: f64,
    /// The lowest wood under it, and where the highest is met.
    pub(super) low: f64,
    pub(super) high: DVec3,
    /// Where along the blade there is any (m along `along` from `on`), and half as long.
    pub(super) middle: f64,
    pub(super) half: f64,
}

/// How far behind a blade that is on `solid` at `on` nothing of that is (m).
pub(super) fn free_behind(solid: &SolidBody, on: DVec3, into: DVec3) -> f64 {
    let met = solid.raycast(on - into * NEAR, -into, LOOKED);
    met.map_or(LOOKED, |hit| hit.distance.max(BACK))
}

/// The wood under a blade laid on `solid` through `on` along `along`, felt over all its width if it
/// is a file, `wide` (m).
pub(super) fn under(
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
    pub(super) fn goes(&self, area: f64) -> f64 {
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
    pub(super) fn area(&self, depth: f64) -> f64 {
        let level = self.tops[0] + depth;
        let over = self.tops.iter().map(|t| (level - t).max(0.0));
        over.sum::<f64>() * self.apart
    }
}
