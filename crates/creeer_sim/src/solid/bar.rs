//! A straight bar moved square to its length among solids (ADR-0158): a file held in the hand. Seen
//! along the bar each convex cell that its length passes is a convex outline, and the bar a
//! rectangle; so whatever stands in its way is met exactly, however thin it is.
//! (Felt with looks 3 mm apart a spike of 2 mm went through between them.)

#[path = "column.rs"]
pub mod column;
#[path = "glide.rs"]
pub mod glide;

use super::{ConvexCell, SolidBody};
use creeer_math::glam::{DVec2, DVec3};

/// A blade's side in the wood by less than this leaves that be (m): `subtract::slab` takes no strip
/// thinner off a cell. So a bar is felt so much narrower than it cuts.
pub const HAIR: f64 = 3e-4;
/// Two things this near touch, and do not overlap (m).
const TOUCH: f64 = 1e-9;

/// How a bar lies in a solid's own frame: a place on its middle line, the way it runs, and the two
/// ways across it that outlines are told in (unit, square to each other).
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub from: DVec3,
    pub along: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    /// From where to where along it there is any of the bar (m from `from`).
    pub ends: (f64, f64),
}

/// The outline of a cell seen along a bar, anticlockwise.
#[derive(Clone, Debug)]
pub struct Outline(pub Vec<DVec2>);

/// The bar across: its middle, the way one of its broad sides faces, and half its size, across that
/// way and along it (m).
#[derive(Clone, Copy, Debug)]
pub struct Across {
    pub at: DVec2,
    pub out: DVec2,
    pub half: DVec2,
}

/// What stops it: how much of its way it goes (0 to 1), which outline it meets and the way that
/// faces there (unit).
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub share: f64,
    pub of: usize,
    pub normal: DVec2,
}

impl SolidBody {
    /// The outlines of all cells the bar's length passes that come within `near` (m) of its middle
    /// line, seen along it.
    pub fn outlines(&self, bar: &Seen, near: f64) -> Vec<Outline> {
        let cells = self.cells();
        (cells.iter())
            .filter(|c| bar.passes(c, near))
            .filter_map(|c| bar.outline(c))
            .collect()
    }
}

impl Seen {
    /// Whether a cell's own box is there at all.
    fn passes(&self, cell: &ConvexCell, near: f64) -> bool {
        let (lo, hi) = cell.bounds;
        let (centre, half) = (0.5 * (lo + hi) - self.from, 0.5 * (hi - lo));
        let far = |way: DVec3| (centre.dot(way), half.dot(way.abs()));
        let (l, r) = far(self.along);
        let within = |(at, r): (f64, f64)| at.abs() < near + r;
        l - r < self.ends.1 && l + r > self.ends.0 && within(far(self.x)) && within(far(self.y))
    }

    /// A cell's outline, of what of it is between the bar's ends.
    fn outline(&self, cell: &ConvexCell) -> Option<Outline> {
        let own = |v: DVec3| {
            let off = v - self.from;
            (
                off.dot(self.along),
                DVec2::new(off.dot(self.x), off.dot(self.y)),
            )
        };
        let mut seen = Vec::with_capacity(cell.vertices.len() + 8);
        for f in &cell.faces {
            for (k, i) in f.ring.iter().enumerate() {
                let (a, pa) = own(cell.vertices[*i]);
                let (b, pb) = own(cell.vertices[f.ring[(k + 1) % f.ring.len()]]);
                if a >= self.ends.0 && a <= self.ends.1 {
                    seen.push(pa);
                }
                for end in [self.ends.0, self.ends.1] {
                    if (a - end) * (b - end) < 0.0 {
                        seen.push(pa.lerp(pb, (end - a) / (b - a)));
                    }
                }
            }
        }
        around(seen).map(Outline)
    }
}

/// The convex outline round `points`, anticlockwise: none of fewer than three corners.
fn around(mut points: Vec<DVec2>) -> Option<Vec<DVec2>> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| (*a - *b).length_squared() < TOUCH * TOUCH);
    let mut hull: Vec<DVec2> = Vec::with_capacity(points.len() + 1);
    let chain = |hull: &mut Vec<DVec2>, p: DVec2, first: usize| {
        while let [.., a, b] = hull[first..] {
            if (b - a).perp_dot(p - b) > 0.0 {
                break;
            }
            hull.pop();
        }
        hull.push(p);
    };
    for p in &points {
        chain(&mut hull, *p, 0);
    }
    let first = hull.len().saturating_sub(1);
    for p in points.iter().rev().skip(1) {
        chain(&mut hull, *p, first);
    }
    hull.pop();
    (hull.len() > 2).then_some(hull)
}

/// From where to where `line` is in what lies between `lo` and `hi`, an axis at a time.
struct Within {
    enters: f64,
    leaves: f64,
    /// The way what is entered faces there.
    normal: DVec2,
}

impl Outline {
    /// Along which part of its way `by` the bar is in this: none if it passes by.
    fn within(&self, bar: &Across, by: DVec2) -> Option<Within> {
        let mut w = Within {
            enters: f64::NEG_INFINITY,
            leaves: f64::INFINITY,
            normal: DVec2::ZERO,
        };
        let sides = (self.0.iter().zip(self.0.iter().cycle().skip(1)))
            .filter_map(|(a, b)| (*b - *a).try_normalize())
            .map(|way| -way.perp());
        for n in [bar.out, bar.out.perp()].into_iter().chain(sides) {
            let r = bar.reaches(n);
            let off = self.0.iter().map(|p| (*p - bar.at).dot(n));
            let (lo, hi) = off.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
            let (lo, hi, goes) = (lo - r, hi + r, by.dot(n));
            if goes.abs() < 1e-14 {
                if lo > -TOUCH || hi < TOUCH {
                    return None;
                }
                continue;
            }
            let (first, last) = (lo / goes, hi / goes);
            let (enters, leaves) = (first.min(last), first.max(last));
            if enters > w.enters {
                (w.enters, w.normal) = (enters, -n * goes.signum());
            }
            w.leaves = w.leaves.min(leaves);
        }
        (w.leaves - w.enters > 1e-12).then_some(w)
    }

    /// How deep the bar is in this, and the shortest way out: none if it is not.
    fn holds(&self, bar: &Across) -> Option<(f64, DVec2)> {
        let sides = (self.0.iter().zip(self.0.iter().cycle().skip(1)))
            .filter_map(|(a, b)| (*b - *a).try_normalize())
            .map(|way| -way.perp());
        let mut least = (f64::MAX, DVec2::ZERO);
        for n in [bar.out, -bar.out, bar.out.perp(), -bar.out.perp()]
            .into_iter()
            .chain(sides)
        {
            let far = self.0.iter().map(|p| (*p - bar.at).dot(n));
            let deep = far.fold(f64::MIN, f64::max) + bar.reaches(n);
            if deep <= TOUCH {
                return None;
            }
            if deep < least.0 {
                least = (deep, n);
            }
        }
        Some(least)
    }

    /// From where to where it goes across, of what of it is between `low` and `high` up.
    pub fn between(&self, (low, high): (f64, f64)) -> Option<(f64, f64)> {
        reach(&self.0, DVec2::Y, (low, high)).map(|(l, h)| (-h, -l))
    }

    /// From where to where it goes up, of what of it is between `left` and `right`.
    pub fn over(&self, (left, right): (f64, f64)) -> Option<(f64, f64)> {
        reach(&self.0, DVec2::X, (left, right))
    }
}

/// From where to where what of `round` is `between` along `way` goes square to that (`way.perp`).
fn reach(round: &[DVec2], way: DVec2, between: (f64, f64)) -> Option<(f64, f64)> {
    let mut found: Option<(f64, f64)> = None;
    let mut adds = |p: DVec2| {
        let off = p.dot(way.perp());
        found = Some(found.map_or((off, off), |(l, h)| (l.min(off), h.max(off))));
    };
    for (a, b) in round.iter().zip(round.iter().cycle().skip(1)) {
        let (at, to) = (a.dot(way), b.dot(way));
        if at >= between.0 && at <= between.1 {
            adds(*a);
        }
        for end in [between.0, between.1] {
            if (at - end) * (to - end) < 0.0 {
                adds(a.lerp(*b, (end - at) / (to - at)));
            }
        }
    }
    found
}

impl Across {
    /// How far it goes from its middle toward `n` (m).
    pub fn reaches(&self, n: DVec2) -> f64 {
        self.half.x * self.out.perp().dot(n).abs() + self.half.y * self.out.dot(n).abs()
    }

    /// What it meets first on its way `by`, if anything. (What it is in already lets it out.)
    pub fn meets(&self, round: &[Outline], by: DVec2) -> Option<Stop> {
        let mut first: Option<Stop> = None;
        for (of, outline) in round.iter().enumerate() {
            let Some(w) = outline.within(self, by) else {
                continue;
            };
            if w.enters >= 1.0 || w.leaves <= 0.0 {
                continue;
            }
            let (share, normal) = if w.enters >= 0.0 {
                (w.enters, w.normal)
            } else {
                match outline.holds(self) {
                    Some((_, out)) if by.dot(out) < 0.0 => (0.0, out),
                    _ => continue,
                }
            };
            if first.is_none_or(|f| share < f.share) {
                first = Some(Stop { share, of, normal });
            }
        }
        first
    }

    /// How far it goes toward `way` (unit) until it is in nothing, `most` at the most (m).
    pub fn clears(&self, round: &[Outline], way: DVec2, most: f64) -> Option<f64> {
        let parts: Vec<Within> = (round.iter())
            .filter_map(|o| o.within(self, way))
            .filter(|w| w.leaves > TOUCH)
            .collect();
        let mut gone = 0.0;
        while let Some(w) =
            (parts.iter()).find(|w| w.enters < gone - TOUCH && w.leaves > gone + TOUCH)
        {
            gone = w.leaves;
            if gone > most {
                return None;
            }
        }
        Some(gone)
    }
}

#[cfg(test)]
#[path = "bar_tests.rs"]
mod tests;
