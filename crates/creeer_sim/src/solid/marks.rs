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
/// A line of soft charcoal, as a drawing's are (ADR-0148): style 3. Rubbed, it comes off onto
/// what is under it.
pub const MARK_COAL: u8 = 3;
/// Where such a line has been rubbed over, smudged: style 4.
pub const MARK_SMUDGE: u8 = 4;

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
/// `MARK_LINE` to `MARK_SMUDGE` — tool-piece data, never
/// a tool identity (LAWS 7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub a: DVec3,
    pub b: DVec3,
    pub style: u8,
}

impl Mark {
    /// The mark's midpoint (m, body-local).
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
        if style > MARK_SMUDGE {
            return Err(r.error("unknown mark style"));
        }
        Ok(Self { a, b, style })
    }
}

impl SolidBody {
    /// Lays one mark (a segment, or a dot when `a == b`) at body-local
    /// points (m) in `style`. A segment continuing the previous
    /// same-style mark — its start within [`COALESCE_TOL_M`] of the
    /// previous end, going on the same way: turned back about their joint
    /// the mark would lie no farther than that off — extends that mark
    /// instead of appending, so a dragged line is one segment however
    /// many contacts laid it; a dot grown into by a following segment
    /// becomes that segment. Returns whether a mark changed. Refuses
    /// (leaving the solid untouched) non-finite points, unknown styles,
    /// an exact repeat of the last mark, and anything past
    /// [`MAX_MARKS`] that would append — all O(1) amortised (the last
    /// mark only).
    pub fn lay_mark(&mut self, a: DVec3, b: DVec3, style: u8) -> bool {
        if !a.is_finite() || !b.is_finite() || style > MARK_SMUDGE {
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
                let along = last.b - last.a;
                let on = b - last.b;
                // Same direction, and the whole mark within tolerance of
                // the way it goes on: extend, don't append. (The joint's
                // own distance from the joined line says nothing of the
                // joints before it: a curve laid in millimetres became one
                // straight line, centimetres off, ADR-0134.)
                if along.dot(on) > 0.0 && along.cross(on).length() <= COALESCE_TOL_M * on.length() {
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

    /// Drops what of the marks no remaining cell contains (the
    /// surface point itself, within a micrometre of float drift): the
    /// wood under it was cut away, so the mark goes with it — no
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

/// What of the marks lies in `cells` (parent frame), a line cut across
/// in its parts: a fragment's inheritance at a sever (its cells are the parent's, before
/// the commit recentres the fragment — marks translate with the cells
/// there, in `translate_cells`).
pub(crate) fn marks_in_cells(cells: &[ConvexCell], marks: &[Mark]) -> Vec<Mark> {
    if cells.is_empty() {
        return Vec::new();
    }
    marks
        .iter()
        .flat_map(|m| parts_in_cells(cells, m))
        .take(MAX_MARKS)
        .collect()
}

/// The least a line keeps of itself (m): shorter than its own width it is
/// no line.
const LEAST_LINE_M: f64 = 0.0002;

/// The parts of mark `m` that lie in `cells`, whole where it all does.
fn parts_in_cells(cells: &[ConvexCell], m: &Mark) -> Vec<Mark> {
    if m.a == m.b {
        return Vec::from_iter(point_in_any_cell(cells, m.a).then_some(*m));
    }
    let along = m.b - m.a;
    let mut within: Vec<(f64, f64)> = Vec::new();
    for cell in cells {
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for f in &cell.faces {
            // Inside where `at + by·t` is not above 0 (Cyrus and Beck).
            let (at, by) = (f.normal.dot(m.a) - f.offset - 1e-6, f.normal.dot(along));
            if by.abs() < 1e-15 {
                if at > 0.0 {
                    to = -1.0;
                }
            } else if by > 0.0 {
                to = to.min(-at / by);
            } else {
                from = from.max(-at / by);
            }
        }
        if to > from {
            within.push((from, to));
        }
    }
    within.sort_by(|a, b| a.0.total_cmp(&b.0));
    // (Cells side by side meet within that micrometre: one part.)
    let mut parts: Vec<(f64, f64)> = Vec::new();
    for (from, to) in within {
        match parts.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => parts.push((from, to)),
        }
    }
    let least = LEAST_LINE_M.min(0.5 * along.length());
    parts
        .into_iter()
        .filter(|(from, to)| (to - from) * along.length() >= least)
        .map(|(from, to)| Mark {
            a: if from > 0.0 { m.a + along * from } else { m.a },
            b: if to < 1.0 { m.a + along * to } else { m.b },
            style: m.style,
        })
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
