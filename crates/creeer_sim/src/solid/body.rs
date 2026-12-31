//! `SolidBody` queries and cell motion (split from `mod.rs` for the line limit).

use super::{ConvexCell, FaceSurface, Shape, SolidBody, SolidHit};
use creeer_math::glam::{DMat3, DVec3};
use std::sync::Arc;

/// The mass properties of one exact cell slice at one density. It holds the slice, so no other can
/// come to lie where it is: another shape is never taken for it, whatever its revision says.
#[derive(Clone, Debug)]
pub(super) struct Measured {
    cells: Arc<[ConvexCell]>,
    density: f64,
    is: (f64, DVec3, DMat3),
}

impl SolidBody {
    /// Overall bounding box `(min, max)` in body-local coordinates.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let cells = self.cells();
        let first = cells.first()?.bounds;
        Some(cells.iter().skip(1).fold(first, |(lo, hi), c| {
            (lo.min(c.bounds.0), hi.max(c.bounds.1))
        }))
    }

    /// Exact `(mass, centroid, inertia_about_centroid)` in body-local coordinates.
    pub fn mass_properties(&self) -> (f64, DVec3, DMat3) {
        let cells = self.cells();
        if let Some(m) = &*self.measured.borrow()
            && Arc::ptr_eq(&m.cells, &cells)
            && m.density.to_bits() == self.density.to_bits()
        {
            return m.is;
        }
        let is = self.measure(&cells);
        *self.measured.borrow_mut() = Some(Measured {
            cells,
            density: self.density,
            is,
        });
        is
    }

    fn measure(&self, cells: &[ConvexCell]) -> (f64, DVec3, DMat3) {
        let vol: f64 = cells.iter().map(|c| c.volume).sum();
        if vol <= 0.0 {
            return (0.0, DVec3::ZERO, DMat3::ZERO);
        }
        let centroid = cells.iter().map(|c| c.centroid * c.volume).sum::<DVec3>() / vol;
        let inertia = cells.iter().fold(DMat3::ZERO, |acc, c| {
            acc + c.inertia_about(self.density, centroid)
        });
        (vol * self.density, centroid, inertia)
    }

    /// Exact fraction of exterior surface area that is still `FaceSurface::Bark` (`0..=1`).
    pub fn bark_fraction(&self) -> f64 {
        let (mut bark, mut total) = (0.0, 0.0);
        for c in self.cells().iter() {
            for (i, f) in c.faces.iter().enumerate() {
                let a = c.face_area(i);
                total += a;
                if f.surface == FaceSurface::Bark {
                    bark += a;
                }
            }
        }
        if total > 0.0 { bark / total } else { 0.0 }
    }

    /// Exact raycast against every convex cell in body-local coordinates.
    pub fn raycast(&self, origin: DVec3, dir: DVec3, max_t: f64) -> Option<SolidHit> {
        let mut best: Option<SolidHit> = None;
        let mut limit = max_t;
        for (idx, cell) in self.cells().iter().enumerate() {
            if let Some((t, normal, surface)) = cell.raycast(origin, dir, limit) {
                limit = t;
                best = Some(SolidHit {
                    distance: t,
                    point: origin + dir * t,
                    normal,
                    surface,
                    cell: idx,
                });
            }
        }
        best
    }

    /// Shifts every cell by `delta` (m); part of a commit, not a message:
    /// it does not bump `revision`. The caller owns the pose compensation.
    pub fn translate_cells(&mut self, delta: DVec3) {
        // The pith axis rides every translate (recenter included): it stays on its stem.
        for p in &mut self.pith {
            *p += delta;
        }
        // Marks ride too: they are on the cells, not floating in the frame.
        for m in &mut self.marks {
            m.a += delta;
            m.b += delta;
        }
        for s in &mut self.shaved {
            s.from += delta;
            s.to += delta;
        }
        self.grain_origin += delta;
        self.materialize();
        let Shape::Cells(rc) = &self.shape else {
            return;
        };
        let mut work: Vec<ConvexCell> = rc.to_vec();
        for c in &mut work {
            for v in &mut c.vertices {
                *v += delta;
            }
            for f in &mut c.faces {
                f.offset += f.normal.dot(delta);
            }
            c.centroid += delta;
            c.bounds = (c.bounds.0 + delta, c.bounds.1 + delta);
        }
        self.shape = Shape::Cells(work.into());
    }

    /// Shifts all cells by `-centroid`, returning it (m) for the caller's
    /// pose compensation. Deterministic from the cells alone.
    pub fn recenter(&mut self) -> DVec3 {
        let (_, centroid, _) = self.mass_properties();
        if centroid.length_squared() < 1e-16 {
            return DVec3::ZERO;
        }
        self.translate_cells(-centroid);
        centroid
    }
}

#[cfg(test)]
mod tests {
    use super::super::{FaceSurface, SolidBase, SolidCut};
    use super::*;

    /// What is kept is never of another shape: asked after each change, it is what a fresh solid of
    /// the same cells says, also of one put in its place at the same revision.
    #[test]
    fn the_mass_properties_are_of_the_shape_it_has_now() {
        let block = |half: DVec3| {
            let surface = FaceSurface::CutWood;
            SolidBody::from_base(SolidBase::Box { half, surface }, "spruce", 450.0, None)
        };
        let is_its_own = |s: &SolidBody| {
            let fresh = SolidBody::from_cells(s.cells().to_vec(), "spruce", s.density, None);
            let own = s.mass_properties();
            assert_eq!(own, fresh.mass_properties());
            assert_eq!(own, s.mass_properties(), "asked again");
            own.0
        };
        let mut s = block(DVec3::new(0.3, 0.1, 0.1));
        let whole = is_its_own(&s);
        let halved = SolidCut::Plane {
            point: DVec3::X * 0.1,
            normal: DVec3::X,
            kerf: 0.01,
            extent: None,
            surface: FaceSurface::CutWood,
        };
        assert!(s.apply(halved).changed);
        let cut = is_its_own(&s);
        assert!(cut < 0.99 * whole, "{cut} of {whole} kg");
        s.translate_cells(DVec3::new(0.0, 0.5, 0.0));
        is_its_own(&s);
        s.density = 900.0;
        assert!((is_its_own(&s) - 2.0 * cut).abs() < 1e-9 * cut);
        s.drop_cache();
        is_its_own(&s);
        let (large, mut small) = (block(DVec3::splat(0.2)), block(DVec3::splat(0.1)));
        assert_eq!(large.revision, small.revision);
        is_its_own(&large);
        small.measured = large.measured.clone();
        assert!((is_its_own(&small) - 3.6).abs() < 1e-9);
    }
}
