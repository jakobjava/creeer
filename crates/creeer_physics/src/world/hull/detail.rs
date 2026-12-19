//! A merged hull bounds a union of cut cells. Keep the original polygons
//! available for queries inside the bound, without generating more hulls.
//! The simulation restores this derived data from the solid on load.
use super::{Edge, Hull};
use crate::world::{hull_narrow::rectangle, shape::Pose};
use creeer_math::glam::{DMat3, DVec3};

#[derive(Clone, Debug, PartialEq)]
pub struct CellSurface {
    vertices: Vec<DVec3>,
    faces: Vec<(DVec3, Vec<usize>)>,
    bounds: (DVec3, DVec3),
}

impl CellSurface {
    /// Source polygons in winding order, with outward normals.
    pub fn new(vertices: &[DVec3], faces: Vec<(DVec3, Vec<usize>)>) -> Self {
        let bounds = vertices.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        Self {
            vertices: vertices.to_vec(),
            faces,
            bounds,
        }
    }
}

impl Hull {
    /// Attach the polygons that were merged into this envelope.
    pub fn set_surfaces(&mut self, cells: Vec<CellSurface>, origin: DVec3) {
        self.detail = (!cells.is_empty()).then(|| (cells.into(), origin));
    }

    pub(in crate::world) fn surfaces(&self) -> impl Iterator<Item = Surface<'_>> {
        let detail = self.detail.as_ref();
        detail
            .is_none()
            .then_some(Surface::Outer(self))
            .into_iter()
            .chain(detail.into_iter().flat_map(|(cells, origin)| {
                cells.iter().map(move |cell| Surface::Cut(cell, *origin))
            }))
    }
}

#[derive(Clone, Copy)]
pub(in crate::world) enum Surface<'a> {
    Outer(&'a Hull),
    Cut(&'a CellSurface, DVec3),
}

impl<'a> Surface<'a> {
    pub fn vertices(self) -> &'a [DVec3] {
        match self {
            Self::Outer(h) => h.vertices(),
            Self::Cut(c, _) => &c.vertices,
        }
    }

    pub fn origin(self) -> DVec3 {
        match self {
            Self::Outer(_) => DVec3::ZERO,
            Self::Cut(_, o) => o,
        }
    }

    pub fn len(self) -> usize {
        match self {
            Self::Outer(h) => h.faces().len(),
            Self::Cut(c, _) => c.faces.len(),
        }
    }

    pub fn face(self, i: usize) -> (DVec3, &'a [usize]) {
        match self {
            Self::Outer(h) => (h.faces[i].normal, &h.faces[i].ring),
            Self::Cut(c, _) => (c.faces[i].0, &c.faces[i].1),
        }
    }

    pub fn plane(self, i: usize) -> (DVec3, f64) {
        match self {
            Self::Outer(h) => (h.faces[i].normal, h.faces[i].offset),
            Self::Cut(c, _) => {
                let (n, ring) = self.face(i);
                (n, n.dot(c.vertices[ring[0]]))
            }
        }
    }

    pub fn rectangle(self, i: usize) -> [DVec3; 4] {
        match self {
            Self::Outer(h) => h.faces[i].rectangle,
            Self::Cut(c, o) => {
                let (n, ring) = self.face(i);
                let points: Vec<_> = ring.iter().map(|&v| c.vertices[v] - o).collect();
                rectangle(&points, n)
            }
        }
    }

    pub fn bounds(self, pose: Pose) -> (DVec3, DVec3) {
        let (lo, hi) = match self {
            Self::Cut(c, _) => c.bounds,
            Self::Outer(h) => h.vertices.iter().fold(
                (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                |(lo, hi), &p| (lo.min(p), hi.max(p)),
            ),
        };
        let centre = pose.position + pose.rotation * ((lo + hi) * 0.5 - self.origin());
        let half = DMat3::from_quat(pose.rotation).abs() * ((hi - lo) * 0.5);
        (centre - half, centre + half)
    }
}

impl CellSurface {
    /// Edge neighbours for the separating-axis test, only for nearby polygons.
    pub(in crate::world) fn edges(&self) -> Vec<Edge> {
        let mut edges = Vec::new();
        for (i, (_, ring)) in self.faces.iter().enumerate() {
            for (a, b) in pairs(ring).filter(|(a, b)| a < b) {
                if let Some(j) = self
                    .faces
                    .iter()
                    .position(|(_, r)| pairs(r).any(|p| p == (b, a)))
                {
                    edges.push(Edge {
                        ends: [a, b],
                        faces: [i, j],
                    });
                }
            }
        }
        edges
    }
}

fn pairs(ring: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}
