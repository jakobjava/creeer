//! Shavings taken off a solid's faces (ADR-0130). One is thinner than any cell can be cut (a
//! tenth of a millimetre; what is under 2 cm3 would leave as dust, a whole end's layer with it),
//! so what the edge has passed over is kept as strips on the face, each as deep as its shaving
//! was thick: where, not only how much. When the whole face has been gone over its plane comes
//! down by the least that is off everywhere; a place worked deep by itself is cut out. The solid
//! loses its matter then, and not before: until then the strips are work done and still owed,
//! as a saw's first strokes are.

use super::clip::{SplitHalf, split_cell};
use super::{ConvexCell, FaceSurface, PlaneExtent, Shape, SolidBody, SolidCut};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// The most strips one solid keeps.
pub const MAX_SHAVED: usize = 512;
/// The least a face's plane comes down at once (m), and how deep one place is worked before it
/// is cut out by itself (m).
const LAYER: f64 = 2e-5;
const HOLLOW: f64 = 0.8e-3;
/// How far apart a face is looked at to tell whether all of it was gone over (m), and at how
/// many places at most.
const LOOK: f64 = 1.5e-3;
const PLACES: f64 = 1500.0;
/// How near a plane is to be the same (m), and a strip's end to be gone on from (m).
const SAME: f64 = 1e-6;
const JOINS: f64 = 2e-4;

/// Where an edge has taken a shaving: it went from `from` to `to` (its middle, on the face),
/// `half` its engaged length to each side, `depth` deep (m, the solid's frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaved {
    pub from: DVec3,
    pub to: DVec3,
    pub half: DVec3,
    pub depth: f64,
}

impl Shaved {
    /// Whether the edge passed over `p`, a point on its face.
    pub fn covers(&self, p: DVec3) -> bool {
        let (way, side) = (self.to - self.from, self.half);
        // p = from + way*a + side*b, in the plane of both.
        let (ww, ws, ss) = (way.dot(way), way.dot(side), side.dot(side));
        let det = ww * ss - ws * ws;
        if det <= 1e-18 {
            return false;
        }
        let off = p - self.from;
        let (ow, os) = (off.dot(way), off.dot(side));
        let a = (ow * ss - os * ws) / det;
        let b = (os * ww - ow * ws) / det;
        let slack = 1e-9;
        (-slack..=1.0 + slack).contains(&a) && b.abs() <= 1.0 + slack
    }

    /// Places all over it, its corners nearly.
    fn places(self) -> impl Iterator<Item = DVec3> {
        (0..=8).flat_map(move |i| {
            (-4..=4).map(move |j| {
                let (a, b) = (0.01 + 0.98 * f64::from(i) / 8.0, 0.98 * f64::from(j) / 4.0);
                self.from + (self.to - self.from) * a + self.half * b
            })
        })
    }

    fn middle(&self) -> DVec3 {
        (self.from + self.to) * 0.5
    }

    fn on(&self, normal: DVec3, offset: f64) -> bool {
        (self.middle().dot(normal) - offset).abs() < SAME
            && self.half.dot(normal).abs() < SAME
            && (self.to - self.from).dot(normal).abs() < SAME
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
        if let Some(last) = self.shaved.last_mut() {
            let way = (last.to - last.from).normalize_or_zero();
            let on = strip.to - last.to;
            let aside = (on - way * on.dot(way)).length();
            if (last.to - strip.from).length() < JOINS
                && (last.half - strip.half).length() < JOINS
                && on.dot(way) > 0.0
                && aside < JOINS
                && (last.depth - strip.depth).abs() < 0.25 * last.depth
            {
                // (As thick as the thinner: no more is off than was taken.)
                last.depth = last.depth.min(strip.depth);
                last.to = strip.to;
                return true;
            }
        }
        if self.shaved.len() >= MAX_SHAVED {
            return false;
        }
        self.shaved.push(strip);
        true
    }

    /// How much of an edge laid on the outer face `normal` through `on`, reaching `half` to each
    /// side, has wood under it (m).
    pub fn engaged(&self, normal: DVec3, on: DVec3, half: DVec3) -> f64 {
        let parts = self.under_line(normal, on, half);
        parts.iter().map(|(a, b)| b - a).sum::<f64>() * half.length()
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

    /// How much is off at `p` on the face `normal`, `offset` (m).
    fn off_at(&self, p: DVec3, normal: DVec3, offset: f64) -> f64 {
        (self.shaved.iter())
            .filter(|s| s.depth > 0.0 && s.on(normal, offset) && s.covers(p))
            .map(|s| s.depth)
            .sum()
    }

    /// The least that is off anywhere on the outer face `normal`, `offset` (m), and its area.
    fn off_everywhere(&self, normal: DVec3, offset: f64) -> f64 {
        let cells = self.cells();
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        let faces = || {
            cells.iter().flat_map(move |c| {
                (c.faces.iter().enumerate())
                    .filter(move |(_, f)| is_plane(f, normal, offset))
                    .map(move |(i, f)| (c, i, f))
            })
        };
        let area: f64 = faces().map(|(c, i, _)| c.face_area(i)).sum();
        let step = LOOK.max((area / PLACES).sqrt());
        let mut least = f64::MAX;
        for (cell, _, face) in faces() {
            let ring: Vec<DVec3> = face.ring.iter().map(|k| cell.vertices[*k]).collect();
            let span = |w: DVec3| {
                ring.iter()
                    .map(|p| p.dot(w))
                    .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
            };
            let ((u0, u1), (v0, v1)) = (span(u), span(v));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let many = |a: f64, b: f64| ((b - a) / step).ceil().clamp(1.0, 4000.0) as u32;
            let (nu, nv) = (many(u0, u1), many(v0, v1));
            for i in 0..nu {
                for j in 0..nv {
                    let at = |a: f64, b: f64, k: u32, n: u32| {
                        a + (b - a) * (f64::from(k) + 0.5) / f64::from(n)
                    };
                    let p = u * at(u0, u1, i, nu) + v * at(v0, v1, j, nv) + normal * offset;
                    if !within(&ring, normal, p) {
                        continue;
                    }
                    least = least.min(self.off_at(p, normal, offset));
                    if least < LAYER {
                        return 0.0;
                    }
                }
            }
        }
        if least < f64::MAX { least } else { 0.0 }
    }

    /// What the strips on the face `normal` at `on` have paid for is taken off, if it is a whole
    /// layer of the face, or a hollow by itself: the matter gone (m3).
    pub fn settle_shaved(&mut self, normal: DVec3, on: DVec3) -> f64 {
        let offset = on.dot(normal);
        let layer = self.off_everywhere(normal, offset);
        if layer >= LAYER {
            return self.lower(normal, offset, layer);
        }
        self.hollow(normal, offset)
    }

    /// The face `normal`, `offset` comes down by `by` (m), its strips with it.
    fn lower(&mut self, normal: DVec3, offset: f64, by: f64) -> f64 {
        let before = self.volume();
        self.materialize();
        let mut work: Vec<ConvexCell> = self.cells().to_vec();
        for cell in &mut work {
            let Some(face) = cell.faces.iter().find(|f| is_plane(f, normal, offset)) else {
                continue;
            };
            let surface = match face.surface {
                FaceSurface::Bark => FaceSurface::CutWood,
                other => other,
            };
            match split_cell(cell, normal, offset - by, surface).0 {
                SplitHalf::Cell(kept) => *cell = kept,
                // (A cell no thicker than the layer: left for the next.)
                SplitHalf::Empty | SplitHalf::Culled => return 0.0,
            }
        }
        self.shape = Shape::Cells(work.into());
        let mut strips = std::mem::take(&mut self.shaved);
        for s in strips.iter_mut().filter(|s| s.on(normal, offset)) {
            let down = normal * by;
            (s.from, s.to) = (s.from - down, s.to - down);
            s.depth = (s.depth - by).max(0.0);
        }
        self.shaved = strips;
        self.forget_covered();
        self.prune_marks();
        self.severed.clear();
        self.revision = self.revision.wrapping_add(1);
        (before - self.volume()).max(0.0)
    }

    /// The place the last strip lies, if it is deep enough and what lies beside it stays.
    fn hollow(&mut self, normal: DVec3, offset: f64) -> f64 {
        let Some(strip) = self.shaved.last().copied() else {
            return 0.0;
        };
        let way = strip.to - strip.from;
        let deep = [-0.8, 0.0, 0.8]
            .into_iter()
            .flat_map(|a| [0.1, 0.5, 0.9].map(|b| strip.from + way * b + strip.half * a))
            .map(|p| self.off_at(p, normal, offset))
            .fold(f64::MAX, f64::min);
        if deep < HOLLOW {
            return 0.0;
        }
        let along = way.normalize_or_zero();
        let side = normal.cross(along);
        let wide = strip.half.dot(side).abs();
        let extent = PlaneExtent {
            center: strip.middle(),
            along,
            half_along: 0.5 * way.length(),
            across: side,
            half_across: wide,
        };
        let mut cut = self.clone();
        let done = cut.apply(SolidCut::Plane {
            point: strip.middle(),
            normal,
            kerf: 2.0 * deep,
            extent: Some(extent),
            surface: FaceSurface::CutWood,
        });
        // (Thin leftovers beside it would go as dust: then it waits until it is deeper.)
        let meant = deep * way.length() * 2.0 * wide;
        // And it parts nothing: a lip left standing beside it stays on.
        let whole = cut.components_with_law(None).len() == 1;
        if !done.changed || done.removed_volume > 1.05 * meant || !whole {
            return 0.0;
        }
        cut.shaved.retain(|s| {
            let gone = s.on(normal, offset) && {
                let from = s.middle() - strip.middle();
                from.dot(along).abs() < extent.half_along && from.dot(side).abs() < wide
            };
            !gone
        });
        *self = cut;
        done.removed_volume
    }

    /// Strips with nothing owed that later ones lie over, wherever there is wood, are seen no
    /// more.
    fn forget_covered(&mut self) {
        let (cells, strips) = (self.cells(), std::mem::take(&mut self.shaved));
        let hidden = |k: usize, s: &Shaved| {
            s.depth <= 0.0
                && s.places().all(|p| {
                    strips[k + 1..].iter().any(|over| over.covers(p))
                        || !super::marks::point_in_any_cell(&cells, p)
                })
        };
        self.shaved = (strips.iter().enumerate())
            .filter(|(k, s)| !hidden(*k, s))
            .map(|(_, s)| *s)
            .collect();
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

fn is_plane(f: &super::ConvexFace, normal: DVec3, offset: f64) -> bool {
    f.normal.dot(normal) > 1.0 - 1e-9 && (f.offset - offset).abs() < SAME
}

/// Whether `p` lies in the convex `ring` seen from `normal`.
fn within(ring: &[DVec3], normal: DVec3, p: DVec3) -> bool {
    (0..ring.len()).all(|k| {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        normal.dot((b - a).cross(p - a)) >= -1e-12
    })
}

#[cfg(test)]
#[path = "shaved_tests.rs"]
mod tests;
