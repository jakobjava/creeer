//! A shaving taken off wood by an edge that lies across all of it (ADR-0160): what is over the edge's
//! way is gone, from its first place to its last, and nothing beside or under that.

use super::bar::Seen;
use super::bar::glide::profile::Profile;
use super::bar::glide::{Set, Shaving};
use super::clip::{CRUMB_VOL, ConvexCell, FaceSurface, SplitHalf, split_finest};
use super::settle::thick;
use super::shapes::{but, merged};
use super::work::Bite;
use super::{Shape, SolidBody};
use crate::items::Edge;
use creeer_materials::MatterLaw;
use creeer_math::glam::{DVec2, DVec3};

/// A share of a cell thinner than this (m) is none.
const NONE: f64 = 1.0e-6;
/// Wood no farther than this over an end of a part is the next one's (m).
const BARELY: f64 = 20.0e-6;
/// A crumb gone from beside a shaving leaves no deeper a pit than this (m).
const PIT: f64 = 50.0e-6;
/// Wood so far from where it is set down is seen (m); and the hand that parts less than this takes
/// no shaving at all.
const LOOKED: f64 = 0.15;
const LEAST: f64 = 0.03e-3;

/// How an edge lies in a solid's own frame and how it is seen, and its way so.
#[derive(Clone, Debug)]
pub struct Peeled {
    pub seen: Seen,
    pub path: Vec<DVec2>,
    /// The way out of the wood where it begins.
    pub out: DVec2,
    /// How high over each straight part of its way its own wood stands (m; `Shaving::stands`): what is
    /// over that is another tooth, or the far side of a gap.
    pub high: Vec<f64>,
}

/// A straight part of its way: the floor it leaves and where that ends.
struct Part {
    out: (DVec3, f64),
    ends: [(DVec3, f64); 2],
    /// Where the edge itself does.
    beside: [(DVec3, f64); 2],
    /// How high its wood stands over the floor (m).
    high: f64,
}

impl Peeled {
    /// What `shaving` takes, gone `far` (m).
    pub fn of(seen: Seen, shaving: &Shaving, far: f64) -> Self {
        let path = shaving.path(far);
        Self {
            seen,
            high: shaving.stands(&path),
            path,
            out: shaving.out,
        }
    }

    fn parts(&self) -> Vec<Part> {
        let path = &self.path;
        let ways: Vec<DVec2> = (path.windows(2))
            .map(|w| (w[1] - w[0]).normalize_or_zero())
            .collect();
        let Some(first) = ways.first() else {
            return Vec::new();
        };
        let side = first.perp().dot(self.out).signum();
        let seen = &self.seen;
        let own = |v: DVec2| seen.x * v.x + seen.y * v.y;
        let plane = |n: DVec2, p: DVec2| (own(n), own(n).dot(seen.from + own(p)));
        let many = ways.len();
        let (n, middle) = (seen.along, seen.along.dot(seen.from));
        let beside = [(-n, -middle - seen.ends.0), (n, middle + seen.ends.1)];
        (0..many)
            .map(|k| {
                let across = |j: usize| (ways[k] + ways[j]).normalize_or(ways[k]);
                let (before, after) = (across(k.saturating_sub(1)), across((k + 1).min(many - 1)));
                let out = ways[k].perp() * side;
                Part {
                    out: plane(out, path[k]),
                    ends: [plane(-before, path[k]), plane(after, path[k + 1])],
                    beside,
                    high: self.high[k],
                }
            })
            .collect()
    }
}

/// How thick `cell` is beyond the plane (m).
fn beyond(cell: &ConvexCell, (n, d): (DVec3, f64)) -> f64 {
    let far = cell.vertices.iter().map(|v| v.dot(n));
    far.fold(f64::MIN, f64::max) - d
}

/// `cell` in two: before the plane, and beyond it.
fn parted(cell: ConvexCell, plane: (DVec3, f64)) -> (Option<ConvexCell>, Option<ConvexCell>) {
    if beyond(&cell, plane) < NONE {
        return (Some(cell), None);
    }
    if beyond(&cell, (-plane.0, -plane.1)) < NONE {
        return (None, Some(cell));
    }
    let half = |h: SplitHalf| match h {
        SplitHalf::Cell(c) => Some(c),
        _ => None,
    };
    let (within, past) = split_finest(&cell, plane.0, plane.1, FaceSurface::CutWood);
    (half(within), half(past))
}

/// Whether `cell` has any wood within all of `bounds` and over the `floor`, however little.
/// (Asked over the floor first, a cell far beside the part, over its floor by 9 um if that went on so
/// far, was cut by that much, and what lay on it let go. Asked by volume, a film with less than a
/// crumb over each part stayed on all of them, and stood over the floor as wood uncut.)
fn is_there(cell: &ConvexCell, bounds: [(DVec3, f64); 5], floor: (DVec3, f64), high: f64) -> bool {
    let bounds = bounds.map(|(n, d)| (n, d - BARELY));
    let mut on_way = DVec3::ZERO;
    let there = cell.faces.iter().any(|f| {
        let ring: Vec<DVec3> = f.ring.iter().map(|v| cell.vertices[*v]).collect();
        let within = bounds.iter().fold(ring, |r, plane| before(&r, *plane));
        within.iter().any(|v| v.dot(floor.0) - floor.1 > NONE)
    });
    if there {
        return true;
    }
    // None of its sides is there: it is all round that or nowhere near.
    let [a, b, top, c, d] = bounds;
    for (one, other) in [(a, b), (c, d)] {
        on_way += one.0 * (0.5 * (one.1 - other.1));
    }
    on_way += top.0 * (top.1 - 0.5 * high - on_way.dot(top.0));
    cell.faces.iter().all(|f| f.normal.dot(on_way) < f.offset)
}

/// What of a polygon is before the plane.
fn before(ring: &[DVec3], (n, d): (DVec3, f64)) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(ring.len() + 1);
    for (k, a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        let (over, next) = (a.dot(n) - d, b.dot(n) - d);
        if over <= 0.0 {
            out.push(*a);
        }
        if (over < 0.0 && next > 0.0) || (over > 0.0 && next < 0.0) {
            out.push(a.lerp(b, over / (over - next)));
        }
    }
    out
}

/// What `part` leaves of `cell`.
fn left(cell: ConvexCell, part: &Part, out: &mut Vec<ConvexCell>) {
    let (n, d) = part.out;
    let ([before, after], [near, far]) = (part.ends, part.beside);
    let bounds = [before, after, (n, d + part.high), near, far];
    if !is_there(&cell, bounds, part.out, part.high) {
        return out.push(cell);
    }
    // (What is left over its floor lies on that, however thin; what is under it stays whole. Parted
    // straight down where the way bends, it was needles from top to bottom: ADR-0160.)
    let (under, mut over) = parted(cell, part.out);
    out.extend(under);
    for plane in bounds {
        let Some(c) = over.take() else { return };
        let (here, past) = parted(c, plane);
        out.extend(past);
        over = here;
    }
}

/// What a cut changed, no longer among what `was`, joined to what it makes one with.
fn joined(cells: &mut Vec<ConvexCell>, was: &[ConvexCell]) {
    let mut new: Vec<bool> = cells.iter().map(|c| !was.contains(c)).collect();
    while let Some(i) = new.iter().rposition(|n| *n) {
        let one = (0..cells.len())
            .filter(|k| *k != i)
            .find_map(|k| Some((k, merged(&cells[k], &cells[i], but(cells, (k, i)))?)));
        new[i] = false;
        if let Some((k, whole)) = one {
            (cells[k], new[k]) = (whole, true);
            cells.swap_remove(i);
            new.swap_remove(i);
        }
    }
}

/// What of a solid an edge lies across, as it is set to it.
#[derive(Clone, Copy, Debug)]
pub struct Laid<'a> {
    pub seen: Seen,
    pub edge: &'a Edge,
    pub law: &'a MatterLaw,
    /// The pair's friction, and the push of the hand (N).
    pub friction: f64,
    pub force: f64,
}

impl SolidBody {
    /// The shaving an edge `laid` across it takes from `p` on, pushed `toward`, held to take one so
    /// thick (m): no thicker than the hand parts with all of it in the wood.
    pub fn shaving(
        &self,
        laid: &Laid<'_>,
        (p, toward): (DVec2, DVec2),
        takes: f64,
    ) -> Option<Shaving> {
        let seen = &laid.seen;
        let wood = self.profile(seen, LOOKED);
        let first = Shaving::of(&wood, p, toward, Set::to(takes))?;
        let normal = seen.x * first.out.x + seen.y * first.out.y;
        let (lo, hi) = self.bounds()?;
        let thick = seen.along.abs().dot(hi - lo).min(laid.edge.length);
        let bite = Bite::of(
            self,
            laid.law,
            laid.edge,
            normal,
            laid.force,
            0.0,
            laid.friction,
        )?;
        let most = bite.most(thick);
        if most < LEAST {
            return None;
        }
        if takes <= most {
            return Some(first);
        }
        Shaving::of(&wood, p, toward, Set::to(most))
    }

    /// It as an edge lying as `seen` sees it.
    pub fn profile(&self, seen: &Seen, near: f64) -> Profile {
        Profile(self.outlines(seen, near))
    }

    /// It without what an edge took off it on its way, and how much that was (m3); none if nothing.
    pub fn peeled(&self, by: &Peeled) -> Option<(Self, f64)> {
        let mut cut = self.clone();
        cut.materialize();
        let mut cells: Vec<ConvexCell> = cut.cells().to_vec();
        let parts = by.parts();
        for part in &parts {
            let mut next = Vec::with_capacity(cells.len() + 3);
            for cell in cells {
                left(cell, part, &mut next);
            }
            cells = next;
        }
        // (A crumb of a film is no loss; a thicker one is a pit in the floor, or beside it, and what
        // lies on it is not let go: 23 mm3 went with one 9 um thick.)
        let was = self.cells();
        let crumb = |c: &ConvexCell| c.volume <= CRUMB_VOL && thick(c) <= PIT && !was.contains(c);
        super::settle::drop_idle(&mut cells, crumb);
        super::settle::settle_shaving(&mut cells);
        if cells.is_empty() {
            return None;
        }
        joined(&mut cells, self.cells().as_ref());
        // (Joined, a face may have moved off some flakes by as much as holds them.)
        super::settle::drop_loose(&mut cells);
        cut.shape = Shape::Cells(cells.into());
        cut.severed.clear();
        cut.prune_marks();
        cut.prune_shaved();
        cut.revision = self.revision.wrapping_add(1);
        let gone = self.volume() - cut.volume();
        (gone > 1e-13).then_some((cut, gone))
    }

    /// It in a frame whose middle is `by` from its own.
    pub fn seen_from(&mut self, by: DVec3) {
        self.translate_cells(-by);
    }
}
