//! When what the edge has taken off a face (`shaved.rs`) is taken off the solid's cells: a whole
//! layer of the face at once, or a place worked deep by itself.

use super::clip::{SplitHalf, split_cell};
use super::shaved::{MAX_SHAVED, Over, Shaved, is_plane};
use super::{ConvexCell, FaceSurface, PlaneExtent, Shape, SolidBody, SolidCut};
use creeer_math::glam::DVec3;

/// The least a face's plane comes down at once (m), and how deep one place is worked before it
/// is cut out by itself (m).
pub(super) const LAYER: f64 = 2e-5;
const HOLLOW: f64 = 1.5e-3;
/// A stroke is of no more strips than this, as a rule.
const LATELY: usize = 12;
/// How far apart a face is looked at to tell whether all of it was gone over (m), and at how
/// many places at most.
const LOOK: f64 = 1.5e-3;
const PLACES: f64 = 1500.0;

impl SolidBody {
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

    /// What the strips on the face `normal` at `on` have paid for is taken off once it is a whole
    /// layer of the face: the matter gone (m3).
    pub fn settle_shaved(&mut self, normal: DVec3, on: DVec3) -> f64 {
        let offset = on.dot(normal);
        let layer = self.off_everywhere(normal, offset);
        if layer >= LAYER {
            return self.lower(normal, offset, layer);
        }
        0.0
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
        self.forget_covered(MAX_SHAVED);
        self.prune_marks();
        self.severed.clear();
        self.revision = self.revision.wrapping_add(1);
        (before - self.volume()).max(0.0)
    }

    /// A place on the face `normal` at `on` worked deep by itself, its stroke done (not the one
    /// under the hand, the last), is cut out if what lies beside it stays: the matter gone (m3).
    /// The wood's surface stays where it was, the strips now lie on the new floor.
    pub fn hollow_shaved(&mut self, normal: DVec3, on: DVec3) -> f64 {
        let offset = on.dot(normal);
        self.forget_covered(LATELY);
        let done = self.shaved.len().saturating_sub(1);
        self.hollows(normal, offset, done)
    }

    /// The deepest place of the first `done` strips, if deep enough.
    fn hollows(&mut self, normal: DVec3, offset: f64, done: usize) -> f64 {
        let square = |s: &Shaved| {
            let way = (s.to - s.from).normalize_or_zero();
            s.half.dot(way).abs() < 0.02 * s.half.length()
        };
        let deepest = (self.shaved[..done].iter())
            .filter(|s| s.depth >= HOLLOW && s.on(normal, offset) && square(s))
            .max_by(|a, b| a.depth.total_cmp(&b.depth))
            .copied();
        let Some(strip) = deepest else {
            return 0.0;
        };
        let (way, deep) = (strip.to - strip.from, strip.depth);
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
        let strips = std::mem::take(&mut self.shaved);
        let mut cut = self.clone();
        self.shaved = strips;
        let gone = cut.apply(SolidCut::Plane {
            point: strip.middle(),
            normal,
            kerf: 2.0 * deep,
            extent: Some(extent),
            surface: FaceSurface::CutWood,
        });
        // (Thin leftovers beside it would go as dust: then it waits.)
        let meant = deep * way.length() * 2.0 * wide;
        // And it parts nothing: a lip left standing beside it stays on.
        let whole = cut.components_with_law(None).len() == 1;
        if !gone.changed || gone.removed_volume > 1.05 * meant || !whole {
            return 0.0;
        }
        let down = normal * deep;
        cut.shaved = (self.shaved.iter())
            .flat_map(|s| {
                let deeper = s.on(normal, offset) && s.depth >= deep;
                let floor = deeper.then(|| Shaved {
                    from: s.from - down,
                    to: s.to - down,
                    depth: s.depth - deep,
                    ..*s
                });
                let inside = s.on(normal, offset)
                    && (*s).places().all(|p| {
                        let from = p - strip.middle();
                        from.dot(along).abs() <= extent.half_along + 1e-9
                            && from.dot(side).abs() <= wide + 1e-9
                    });
                [(!inside).then_some(*s), floor].into_iter().flatten()
            })
            .take(MAX_SHAVED)
            .collect();
        *self = cut;
        gone.removed_volume
    }

    /// Strips that ones as deep or deeper lie over, wherever there is wood, are no surface any
    /// more: looked for where the last `lately` of them lie.
    pub(super) fn forget_covered(&mut self, lately: usize) {
        let (cells, strips) = (self.cells(), std::mem::take(&mut self.shaved));
        // (Most lie nowhere near each other: told by a ball about each.)
        let balls: Vec<(DVec3, f64)> = (strips.iter())
            .map(|s| (s.middle(), 0.5 * (s.to - s.from).length() + s.half.length()))
            .collect();
        let mut kept = vec![true; strips.len()];
        let mut over: Vec<Over> = Vec::new();
        let new = strips.len().saturating_sub(lately);
        let near = |a: &(DVec3, f64), b: &(DVec3, f64)| {
            let reach = a.1 + b.1;
            (a.0 - b.0).length_squared() < reach * reach
        };
        for (k, s) in strips.iter().enumerate() {
            if !balls[new..].iter().any(|b| near(b, &balls[k])) {
                continue;
            }
            let n = (s.to - s.from).cross(s.half).normalize_or_zero();
            over.clear();
            over.extend(
                (strips.iter().zip(&balls).enumerate()).filter_map(|(i, (o, ball))| {
                    let deeper = o.depth > s.depth || (o.depth >= s.depth && i > k);
                    (deeper && near(ball, &balls[k]) && kept[i] && o.on(n, s.to.dot(n)))
                        .then(|| o.over())
                }),
            );
            kept[k] = over.is_empty()
                || !s.places().all(|p| {
                    over.iter().any(|o| o.covers(p)) || !super::marks::point_in_any_cell(&cells, p)
                });
        }
        let strips = (strips.iter().zip(kept))
            .filter_map(|(s, kept)| kept.then_some(*s))
            .collect();
        self.shaved = strips;
    }
}

/// Whether `p` lies in the convex `ring` seen from `normal`.
fn within(ring: &[DVec3], normal: DVec3, p: DVec3) -> bool {
    (0..ring.len()).all(|k| {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        normal.dot((b - a).cross(p - a)) >= -1e-12
    })
}
