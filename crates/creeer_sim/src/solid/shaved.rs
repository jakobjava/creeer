//! Shavings taken off a solid's faces (ADR-0130, ADR-0137). One is thinner than any cell can be
//! cut (a tenth of a millimetre; what is under 2 cm3 would leave as dust, a whole end's layer
//! with it), so where the edge has passed is kept as strips on the face, each as deep below it as
//! the edge went there; where they lie over each other the deepest is the wood's surface. When
//! the whole face has been gone over its plane comes down by the least that is off everywhere; a
//! place worked deep by itself is cut out (`shaved_settle.rs`). The solid loses its matter then,
//! and not before: until then the strips are work done and still owed, as a saw's first strokes
//! are.

use super::{ConvexCell, Mark, SolidBody};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// The most strips one solid may come with, and the most it keeps: past that the least of them
/// goes for a new one (what looks each stroke over grows as their square).
pub const MAX_SHAVED: usize = 512;
const KEPT: usize = 128;
/// How near a plane is to be the same (m), and a strip's end to be gone on from (m).
const SAME: f64 = 1e-6;
const JOINS: f64 = 2e-4;
/// How much deeper or less deep a strip may go on and still be the same (m).
const LEVEL: f64 = 3e-5;
/// How many of the last strips one may go on from: the edge lies on so many heights at once.
const AT_ONCE: usize = 4;
/// How deep the groove of a drawn line is (m): shaved deeper, it is gone.
const GROOVE: f64 = 1.5e-4;

/// Where an edge has taken a shaving: it went from `from` to `to` (its middle, on the face),
/// `half` its length to each side, `depth` below the face (m, the solid's frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaved {
    pub from: DVec3,
    pub to: DVec3,
    pub half: DVec3,
    pub depth: f64,
}

impl Shaved {
    /// Where it lies, ready to be asked of many places.
    pub(super) fn over(&self) -> Over {
        let (way, side) = (self.to - self.from, self.half);
        // p = from + way*a + side*b, in the plane of both.
        let (ww, ws, ss) = (way.dot(way), way.dot(side), side.dot(side));
        let det = ww * ss - ws * ws;
        let by = if det <= 1e-18 { f64::NAN } else { 1.0 / det };
        Over {
            from: self.from,
            along: (way * ss - side * ws) * by,
            across: (side * ww - way * ws) * by,
        }
    }

    /// Whether the edge passed over `p`, a point on its face.
    pub fn covers(&self, p: DVec3) -> bool {
        self.over().covers(p)
    }

    /// The part of the line from `a` to `b` on its face that it passed over (shares of it).
    pub fn under(&self, a: DVec3, b: DVec3) -> Option<(f64, f64)> {
        let over = self.over();
        let ((a0, b0), (a1, b1)) = (over.within(a), over.within(b));
        if !(a0 + b0 + a1 + b1).is_finite() {
            return None;
        }
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for (v0, v1, lo, hi) in [(a0, a1, 0.0, 1.0), (b0, b1, -1.0, 1.0)] {
            let by = v1 - v0;
            if by.abs() < 1e-12 {
                if v0 < lo || v0 > hi {
                    return None;
                }
                continue;
            }
            let (s, t) = ((lo - v0) / by, (hi - v0) / by);
            from = from.max(s.min(t));
            to = to.min(s.max(t));
        }
        (to >= from).then_some((from, to))
    }

    /// Its middle, on its face (m).
    pub fn middle(&self) -> DVec3 {
        (self.from + self.to) * 0.5
    }

    /// Places all over it, its corners nearly.
    pub(super) fn places(self) -> impl Iterator<Item = DVec3> {
        (0..=8).flat_map(move |i| {
            (-4..=4).map(move |j| {
                let (a, b) = (0.01 + 0.98 * f64::from(i) / 8.0, 0.98 * f64::from(j) / 4.0);
                self.from + (self.to - self.from) * a + self.half * b
            })
        })
    }

    /// Whether it lies on the plane `normal`, `offset`.
    pub fn on(&self, normal: DVec3, offset: f64) -> bool {
        (self.middle().dot(normal) - offset).abs() < SAME
            && self.half.dot(normal).abs() < SAME
            && (self.to - self.from).dot(normal).abs() < SAME
    }
}

/// A strip's place on its face: its own ways, along it and across.
#[derive(Clone, Copy, Debug)]
pub(super) struct Over {
    from: DVec3,
    along: DVec3,
    across: DVec3,
}

impl Over {
    /// Where `p` lies in it: how far along its way (0 to 1), and across (-1 to 1).
    fn within(&self, p: DVec3) -> (f64, f64) {
        let off = p - self.from;
        (off.dot(self.along), off.dot(self.across))
    }

    pub fn covers(&self, p: DVec3) -> bool {
        let slack = 1e-9;
        let (a, b) = self.within(p);
        (-slack..=1.0 + slack).contains(&a) && b.abs() <= 1.0 + slack
    }
}

impl Encode for Shaved {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.from);
        w.put(&self.to);
        w.put(&self.half);
        w.f64(self.depth);
    }
}

impl Decode for Shaved {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let (from, to, half) = (r.get()?, r.get()?, r.get()?);
        let depth = r.finite()?;
        if depth < 0.0 {
            return Err(r.error("a shaving less than nothing thick"));
        }
        Ok(Self {
            from,
            to,
            half,
            depth,
        })
    }
}

impl SolidBody {
    /// The edge goes on over the face facing `normal`: `strip` joins the last if it goes on
    /// from it straight and as thick. Whether it was kept.
    pub fn shave(&mut self, strip: Shaved) -> bool {
        let finite = strip.from.is_finite() && strip.to.is_finite() && strip.half.is_finite();
        if !(finite && strip.depth > 0.0 && strip.depth.is_finite()) || strip.from == strip.to {
            return false;
        }
        self.rub_out(&strip);
        let last = self.shaved.len().saturating_sub(AT_ONCE);
        let goes_on = |last: &Shaved| {
            let way = (last.to - last.from).normalize_or_zero();
            let on = strip.to - last.to;
            let aside = (on - way * on.dot(way)).length();
            (last.to - strip.from).length() < JOINS
                && (last.half - strip.half).length() < JOINS
                && on.dot(way) > 0.0
                && aside < JOINS
                && (last.depth - strip.depth).abs() < LEVEL
        };
        if let Some(last) = self.shaved[last..].iter_mut().rev().find(|s| goes_on(s)) {
            // (As deep as the less deep: no more is off than was taken.)
            last.depth = last.depth.min(strip.depth);
            last.to = strip.to;
            return true;
        }
        if self.shaved.len() >= KEPT {
            // The least of them goes, not the work under the hand.
            let size = |s: &Shaved| s.depth * (s.to - s.from).cross(s.half).length();
            let least = (0..self.shaved.len())
                .min_by(|a, b| size(&self.shaved[*a]).total_cmp(&size(&self.shaved[*b])));
            self.shaved.remove(least.unwrap_or(0));
        }
        self.shaved.push(strip);
        true
    }

    /// The strip going on from `at` on its plane, if the edge was there: how deep it went (m).
    pub fn went_to(&self, at: DVec3) -> Option<f64> {
        let last = self.shaved.len().saturating_sub(AT_ONCE);
        (self.shaved[last..].iter().rev())
            .find(|s| (s.to - at).length() < JOINS)
            .map(|s| s.depth)
    }

    /// Lines drawn where `strip` goes deeper than the wood was are gone from there.
    fn rub_out(&mut self, strip: &Shaved) {
        if self.marks.is_empty() || strip.depth < GROOVE {
            return;
        }
        let Some(normal) = (strip.to - strip.from).cross(strip.half).try_normalize() else {
            return;
        };
        let offset = strip.to.dot(normal);
        let marks = std::mem::take(&mut self.marks);
        for m in marks {
            let on = |p: DVec3| (p.dot(normal) - offset).abs() < 1e-5;
            let Some((from, to)) = strip.under(m.a, m.b).filter(|_| on(m.a) && on(m.b)) else {
                self.marks.push(m);
                continue;
            };
            let at = |t: f64| m.a + (m.b - m.a) * t;
            if self.off_at(at(0.5 * (from + to)), normal, offset) + 1e-6 >= strip.depth {
                self.marks.push(m);
                continue;
            }
            let long = (m.b - m.a).length();
            for (a, b) in [(0.0, from), (to, 1.0)] {
                if (b - a) * long > GROOVE {
                    self.marks.push(Mark {
                        a: at(a),
                        b: at(b),
                        ..m
                    });
                }
            }
        }
        self.marks.truncate(super::MAX_MARKS);
    }

    /// The parts of a line on the outer face `normal`, through `on` and `half` to each side, that
    /// have wood under them: from and to, in halves from `on` (-1 to 1), in order.
    pub fn under_line(&self, normal: DVec3, on: DVec3, half: DVec3) -> Vec<(f64, f64)> {
        let offset = on.dot(normal);
        let cells = self.cells();
        let faces = (cells.iter())
            .flat_map(|c| c.faces.iter().map(move |f| (c, f)))
            .filter(|(_, f)| is_plane(f, normal, offset));
        let mut under: Vec<(f64, f64)> = Vec::new();
        for (cell, face) in faces {
            // The line cut to the ring, side by side (Cyrus and Beck).
            let (mut a, mut b) = (-1.0_f64, 1.0_f64);
            for k in 0..face.ring.len() {
                let p = cell.vertices[face.ring[k]];
                let q = cell.vertices[face.ring[(k + 1) % face.ring.len()]];
                let inward = normal.cross(q - p);
                let (from, by) = (inward.dot(on - p), inward.dot(half));
                if by.abs() < 1e-15 {
                    if from < 0.0 {
                        (a, b) = (1.0, -1.0);
                    }
                } else if by > 0.0 {
                    a = a.max(-from / by);
                } else {
                    b = b.min(-from / by);
                }
            }
            if b > a {
                under.push((a, b));
            }
        }
        under.sort_by(|a, b| a.0.total_cmp(&b.0));
        under
    }

    /// How far below the face `normal`, `offset` the wood is at `p` on it (m).
    pub fn off_at(&self, p: DVec3, normal: DVec3, offset: f64) -> f64 {
        (self.shaved.iter())
            .filter(|s| s.depth > 0.0 && s.on(normal, offset) && s.covers(p))
            .map(|s| s.depth)
            .fold(0.0, f64::max)
    }

    /// Strips whose wood a cut has taken go with it.
    pub(super) fn prune_shaved(&mut self) {
        if self.shaved.is_empty() {
            return;
        }
        let cells = self.cells();
        self.shaved = shaved_in_cells(&cells, &self.shaved);
    }
}

/// The strips that lie on `cells`: a piece's share when a solid parts.
pub(crate) fn shaved_in_cells(cells: &[ConvexCell], strips: &[Shaved]) -> Vec<Shaved> {
    (strips.iter())
        .filter(|s| {
            s.places()
                .any(|p| super::marks::point_in_any_cell(cells, p))
        })
        .copied()
        .collect()
}

pub(super) fn is_plane(f: &super::ConvexFace, normal: DVec3, offset: f64) -> bool {
    f.normal.dot(normal) > 1.0 - 1e-9 && (f.offset - offset).abs() < SAME
}

#[cfg(test)]
#[path = "shaved_tests.rs"]
mod tests;
