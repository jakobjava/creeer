//! The wood under a blade that is drawn along it (`stroke.rs`), felt from behind.

use super::*;

/// The wood under a blade, felt all along it.
pub(super) struct Under {
    /// How deep it lies (m along `into` from the origin), the highest first; and how far apart the
    /// places are (m).
    pub(super) tops: Vec<f64>,
    apart: f64,
    /// The lowest wood under it.
    pub(super) low: f64,
    /// Where along the blade there is any (m along `along` from `on`), and half as long.
    pub(super) middle: f64,
    pub(super) half: f64,
}

/// The wood under a blade laid on `solid` through `on` along `along`.
pub(super) fn under(
    solid: &SolidBody,
    (on, into, along): (DVec3, DVec3, DVec3),
    length: f64,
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
    let (mut tops, mut low) = (Vec::new(), f64::MIN);
    let (mut first, mut last) = (f64::MAX, f64::MIN);
    for k in 0..FELT {
        let off = from + apart * (f64::from(k) + 0.5);
        let p = on + along * off;
        if let Some(hit) = solid.raycast(p - into * LOOKED, into, 2.0 * LOOKED) {
            tops.push(hit.point.dot(into));
            (first, last) = (first.min(off), last.max(off));
            if let Some(under) = solid.raycast(p + into * LOOKED, -into, 2.0 * LOOKED) {
                low = low.max(under.point.dot(into));
            }
        }
    }
    tops.sort_by(f64::total_cmp);
    (!tops.is_empty() && low > tops[0]).then_some(Under {
        tops,
        apart,
        low,
        middle: 0.5 * (first + last),
        half: 0.5 * (last - first + apart),
    })
}

/// No higher than this is the lip beside a cut that begins on a slope (m).
const LIP: f64 = 5.0e-3;

/// How much higher the wood is at either side of a blade whose middle is on it at `on`, `aside` from
/// there (m). (Left standing, a lip 1.7 mm high held a saw leant 57 degrees up out of its own cut.)
pub(super) fn lip(solid: &SolidBody, (on, into, aside): (DVec3, DVec3, DVec3)) -> f64 {
    let rises = |aside: DVec3| {
        let hit = solid.raycast(on + aside - into * LIP, into, LIP)?;
        // (Begun within the wood it is a wall, no lip.)
        (hit.distance > 1e-6).then_some(LIP - hit.distance)
    };
    let [a, b] = [aside, -aside].map(|w| rises(w).unwrap_or(0.0));
    a.max(b)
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
