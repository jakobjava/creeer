//! `SolidBody` queries and cell motion (split from `mod.rs` for the line limit).

use super::{ConvexCell, FaceSurface, Shape, SolidBody, SolidHit};
use creeer_math::glam::{DMat3, DVec3};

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
