//! What a push takes off a face no wider than the edge is long, a tooth's side say, is gone once it
//! is over (ADR-0150): right there, from one end of its way to the other, and nowhere else. (Across
//! a face wider than the edge every push would leave cells of its own: `shaved_settle.rs`.)

use super::clip::{SplitHalf, split_fine};
use super::shapes::{but, merged};
use super::shaved::Shaved;
use super::shaved_settle::LAYER;
use super::{ConvexCell, FaceSurface, Shape, SolidBody};
use creeer_math::glam::DVec3;

/// An end of a push so near an end of the wood, or of what was pared before, is that (m).
const NEAR: f64 = 2.0e-3;
/// Heights over a face as near as this are the same (m).
const SAME: f64 = 1.0e-6;

/// How far `cell` goes along `way`: from, to.
fn span(cell: &ConvexCell, way: DVec3) -> (f64, f64) {
    (cell.vertices.iter().map(|v| v.dot(way)))
        .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
}

/// `cell` in two across `way` at `at`: before it, and past it; whole, if one were next to nothing.
fn parted(cell: ConvexCell, way: DVec3, at: f64) -> (Option<ConvexCell>, Option<ConvexCell>) {
    let (lo, hi) = span(&cell, way);
    if at < lo + NEAR {
        return (None, Some(cell));
    }
    if at > hi - NEAR {
        return (Some(cell), None);
    }
    match split_fine(&cell, way, at, FaceSurface::CutWood) {
        (SplitHalf::Cell(before), SplitHalf::Cell(past)) => (Some(before), Some(past)),
        (SplitHalf::Cell(_), _) => (Some(cell), None),
        _ => (None, Some(cell)),
    }
}

impl SolidBody {
    /// The push is over: what it and those before it took off the faces facing `normal`, the edge
    /// past the wood on both sides, is taken off the wood itself (m3).
    pub fn pared(&mut self, normal: DVec3) -> f64 {
        let mut strips: Vec<Shaved> = (self.shaved.iter())
            .filter(|s| s.depth >= LAYER && s.on(normal, s.to.dot(normal)) && self.spans(s, normal))
            .copied()
            .collect();
        if strips.is_empty() {
            return 0.0;
        }
        // (The deepest first: where it went the others have nothing left to take.)
        strips.sort_by(|a, b| b.depth.total_cmp(&a.depth));
        let mut cut = self.clone();
        cut.materialize();
        let mut work: Vec<ConvexCell> = cut.cells().to_vec();
        let mut low: Vec<ConvexCell> = Vec::new();
        for s in &strips {
            let mut left = Vec::with_capacity(work.len() + 2);
            for cell in work {
                left.extend(lowered(cell, s, normal, &mut low));
            }
            work = left;
        }
        if low.is_empty() {
            return 0.0;
        }
        joined(&mut low, &mut work);
        work.append(&mut low);
        cut.shape = Shape::Cells(work.into());
        cut.severed.clear();
        if cut.components_with_law(None).len() != 1 {
            return 0.0;
        }
        cut.shaved.retain(|s| !strips.contains(s));
        cut.prune_shaved();
        cut.prune_marks();
        cut.revision = cut.revision.wrapping_add(1);
        let gone = self.volume() - cut.volume();
        *self = cut;
        gone.max(0.0)
    }

    /// Whether the edge of `s` went past the wood on both its sides, all along its way.
    fn spans(&self, s: &Shaved, normal: DVec3) -> bool {
        let cells = self.cells();
        let under = -normal * (0.5 * s.depth);
        [0.1, 0.5, 0.9].into_iter().all(|a| {
            let on = s.from + (s.to - s.from) * a + under;
            [s.half, -s.half]
                .into_iter()
                .all(|half| !super::marks::point_in_any_cell(&cells, on + half))
        })
    }
}

/// What of `cell` the push `s` left as it was; what it lowered goes to `low`.
fn lowered(
    cell: ConvexCell,
    s: &Shaved,
    normal: DVec3,
    low: &mut Vec<ConvexCell>,
) -> Vec<ConvexCell> {
    let offset = s.to.dot(normal);
    let (edge, half) = (s.half.normalize_or_zero(), s.half.length());
    let (top, side) = (span(&cell, normal).1, span(&cell, edge));
    let mid = s.to.dot(edge);
    let under = top < offset + SAME && top > offset - s.depth + SAME;
    // Along the push, square to the edge, which may lie aslant to it.
    let mut way = edge.cross(normal);
    if way.dot(s.to - s.from) < 0.0 {
        way = -way;
    }
    let (from, to) = (s.from.dot(way), s.to.dot(way));
    let (lo, hi) = span(&cell, way);
    let beside = side.1 < mid - half || side.0 > mid + half;
    if !under || beside || from > hi - NEAR || to < lo + NEAR {
        return vec![cell];
    }
    let (before, rest) = parted(cell, way, from);
    let mut left: Vec<ConvexCell> = before.into_iter().collect();
    let Some(rest) = rest else { return left };
    let (under, past) = parted(rest, way, to);
    left.extend(past);
    if let Some(under) = under {
        let surface = FaceSurface::CutWood;
        if let SplitHalf::Cell(kept) = split_fine(&under, normal, offset - s.depth, surface).0 {
            low.push(kept);
        }
    }
    left
}

/// Those of `low` that make one with a neighbour do.
fn joined(low: &mut Vec<ConvexCell>, others: &mut Vec<ConvexCell>) {
    let mut i = 0;
    while i < low.len() {
        let none = usize::MAX;
        let found = (others.iter().enumerate()).find_map(|(k, o)| {
            let rest = but(low, (i, none)).chain(but(others, (k, none)));
            Some((k, merged(&low[i], o, rest)?))
        });
        if let Some((k, whole)) = found {
            others.swap_remove(k);
            low[i] = whole;
            continue;
        }
        let found = (i + 1..low.len()).find_map(|k| {
            let rest = but(low, (i, k)).chain(others.iter());
            Some((k, merged(&low[i], &low[k], rest)?))
        });
        if let Some((k, whole)) = found {
            low.remove(k);
            low[i] = whole;
            continue;
        }
        i += 1;
    }
}
