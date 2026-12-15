//! Marks on a solid (research `g3-drafting-jig` §3.3, §4 step 1): lines
//! and pricks a player lays on a face with a held point are matter-data
//! on the [`SolidBody`] — body-local segments/dots carried in the spec
//! (save v32+), replicated to everyone, saved with the solid, and pruned
//! with the cells under them when a cut takes that wood away. A mark is
//! a line in the world, never a guide rail or a number (LAWS 8): later
//! cuts ignore marks entirely.

use super::{ConvexCell, SolidBody};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// A scribed line (a scribe's point dragged): style 0.
pub const MARK_LINE: u8 = 0;
/// A pricked dot (an awl's tap, `a == b`): style 1.
pub const MARK_PRICK: u8 = 1;
/// A chalk line (soft white mineral rubbed along a face): style 2. No
/// chalk material ships in the pack yet (see the ADR), so no made tool
/// lays this style today; the spec carries it for when one does.
pub const MARK_CHALK: u8 = 2;

/// The most marks one solid carries: a scribbled-solid bound, sized like
/// the cell caps (a face a player can reach holds at most a few hundred
/// purposeful marks; 2048 leaves generous working room while bounding
/// spec bytes at ~100 kB worst case). Refused beyond it, never evicted.
pub const MAX_MARKS: usize = 2048;

/// Lateral deviation (m) over which a consecutive same-style segment
/// coalesces into the previous mark: 0.5 mm — the width of the scribe
/// line itself (research §1.3: knife lines are 0.2–0.5 mm wide), so a
/// merged line never visibly leaves the path the point travelled.
const COALESCE_TOL_M: f64 = 0.0005;

/// One mark on a face, body-local (m): the segment `a`→`b` the point
/// travelled, or a dot when `a == b` (a prick). `style` is one of
/// [`MARK_LINE`]/[`MARK_PRICK`]/[`MARK_CHALK`] — tool-piece data, never
/// a tool identity (LAWS 7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub a: DVec3,
    pub b: DVec3,
    pub style: u8,
}

impl Mark {
    /// The mark's midpoint (m, body-local): the point pruning and
    /// fragment inheritance judge by.
    pub fn midpoint(&self) -> DVec3 {
        (self.a + self.b) * 0.5
    }
}

impl Encode for Mark {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.a);
        w.put(&self.b);
        w.u8(self.style);
    }
}

impl Decode for Mark {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let a = r.get()?;
        let b = r.get()?;
        let style = r.u8()?;
        if style > MARK_CHALK {
            return Err(r.error("unknown mark style"));
        }
        Ok(Self { a, b, style })
    }
}

impl SolidBody {
    /// Lays one mark (a segment, or a dot when `a == b`) at body-local
    /// points (m) in `style`. A segment continuing the previous
    /// same-style mark — its start within [`COALESCE_TOL_M`] of the
    /// previous end, the joint deviating no more than that from the
    /// joined line, travelled in the same direction — extends that mark
    /// instead of appending, so a dragged line is one segment however
    /// many contacts laid it; a dot grown into by a following segment
    /// becomes that segment. Returns whether a mark changed. Refuses
    /// (leaving the solid untouched) non-finite points, unknown styles,
    /// an exact repeat of the last mark, and anything past
    /// [`MAX_MARKS`] that would append — all O(1) amortised (the last
    /// mark only).
    pub fn lay_mark(&mut self, a: DVec3, b: DVec3, style: u8) -> bool {
        if !a.is_finite() || !b.is_finite() || style > MARK_CHALK {
            return false;
        }
        if a == b {
            // A dot: the same prick pressed again is still one prick.
            if let Some(last) = self.marks.last()
                && last.style == style
                && last.a == last.b
                && last.a == a
            {
                return false;
            }
            return self.push_mark(Mark { a, b, style });
        }
        if let Some(last) = self.marks.last_mut()
            && last.style == style
        {
            if *last == (Mark { a, b, style }) {
                return false;
            }
            if last.a == last.b && (last.a - a).length() <= COALESCE_TOL_M {
                // A first press (dot) grown into by its successor.
                last.b = b;
                return true;
            }
            if last.a != last.b && (last.b - a).length() <= COALESCE_TOL_M {
                let joined = b - last.a;
                let along = last.b - last.a;
                let len = joined.length();
                // Same direction, and the joint within tolerance of the
                // joined line: extend, don't append.
                if len > 0.0
                    && along.dot(b - last.b) > 0.0
                    && along.cross(joined).length() / len <= COALESCE_TOL_M
                {
                    last.b = b;
                    return true;
                }
            }
        }
        self.push_mark(Mark { a, b, style })
    }

    fn push_mark(&mut self, mark: Mark) -> bool {
        if self.marks.len() >= MAX_MARKS {
            return false;
        }
        self.marks.push(mark);
        true
    }

    /// Drops marks whose midpoint no remaining cell contains (the
    /// surface point itself, within a micrometre of float drift): the
    /// wood under them was cut away, so the mark goes with it — no
    /// floating ink. Runs after every cell-changing cut (in
    /// [`SolidBody::apply`]); a sever moves no matter and prunes nothing.
    pub fn prune_marks(&mut self) {
        if self.marks.is_empty() {
            return;
        }
        let cells = self.cells();
        let marks = std::mem::take(&mut self.marks);
        self.marks = marks_in_cells(&cells, &marks);
    }
}

/// The marks whose midpoint lies in one of `cells` (parent frame): a
/// fragment's inheritance at a sever (its cells are the parent's, before
/// the commit recentres the fragment — marks translate with the cells
/// there, in `translate_cells`).
pub(crate) fn marks_in_cells(cells: &[ConvexCell], marks: &[Mark]) -> Vec<Mark> {
    if cells.is_empty() {
        return Vec::new();
    }
    marks
        .iter()
        .copied()
        .filter(|m| point_in_any_cell(cells, m.midpoint()))
        .collect()
}

/// Whether `p` (m) is inside some cell: within every face plane,
/// allowing 1 µm past a plane for float drift (a mark laid exactly on a
/// face stays on it through recentring translates).
pub(crate) fn point_in_any_cell(cells: &[ConvexCell], p: DVec3) -> bool {
    cells
        .iter()
        .any(|c| c.faces.iter().all(|f| f.normal.dot(p) <= f.offset + 1e-6))
}
