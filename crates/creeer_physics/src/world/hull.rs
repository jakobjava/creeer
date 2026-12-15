//! Convex hulls: the collision shape of anything convex with flat faces (a rock, a wedge, a
//! cut stone, a casing).
//!
//! A hull is built from points (incremental construction: a tetrahedron of extreme points,
//! then each point outside the hull so far replaces the faces it sees with a fan from the
//! horizon). Triangles in one plane are merged into one face, a convex polygon, and corners
//! that lie on a straight edge are dropped: a face presses as one flat punch of its whole
//! area (`contact/patch.rs`), so a square face split in two triangles would be stiffer than
//! the square. The hull is centred on its centroid, where its body's node is, and its mass
//! properties are exact for a solid of uniform density.

use super::hull_build::{edges, merge, triangles};
use super::hull_narrow::rectangle;
use creeer_math::glam::{DMat3, DVec3};

/// A face of a hull.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// Outward unit normal.
    pub normal: DVec3,
    /// n·x on the face (m).
    pub offset: f64,
    /// Its corners (indices into the hull's vertices), counter-clockwise seen from outside.
    pub ring: Vec<usize>,
    /// The rectangle of least area around it (`hull_narrow::rectangle`), in the hull's frame:
    /// its patch's corners. Found once, so a face whose rectangles tie keeps the same one
    /// however the hull turns. (Found again at every step in the world's frame, a rock's face
    /// cycled through three, its corners' friction anchors were lost each time, and it crept
    /// down a hump, F5.)
    pub rectangle: [DVec3; 4],
}

/// An edge of a hull: its two corners and the faces on either side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    /// The corners (indices into the hull's vertices).
    pub ends: [usize; 2],
    /// The face that runs from `ends[0]` to `ends[1]` around its ring, and the other.
    pub faces: [usize; 2],
}

/// A convex polyhedron centred on its centroid.
#[derive(Clone, Debug, PartialEq)]
pub struct Hull {
    vertices: Vec<DVec3>,
    faces: Vec<Face>,
    edges: Vec<Edge>,
    volume: f64,
    /// ∫ x·xᵀ dV / V about the centroid (m²).
    spread: DMat3,
    radius: f64,
}

/// Why points make no hull.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HullError {
    /// A point is not finite.
    NotFinite,
    /// The points lie in one plane (or on a line, or are one point): no volume.
    Flat,
}

/// Points this close to a plane, relative to the points' extent, lie in it.
const PLANAR: f64 = 1e-9;

impl Hull {
    /// The hull of `points`, centred on its centroid, and where that centroid was.
    ///
    /// # Errors
    /// If a point is not finite or the points enclose no volume.
    pub fn new(points: &[DVec3]) -> Result<(Self, DVec3), HullError> {
        if points.iter().any(|p| !p.is_finite()) {
            return Err(HullError::NotFinite);
        }
        let (lo, hi) = points.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        let eps = PLANAR * (hi - lo).length();
        let triangles = triangles(points, eps)?;
        let (vertices, faces) = merge(points, &triangles, eps);
        let mut hull = Self {
            edges: edges(&faces),
            vertices,
            faces,
            volume: 0.0,
            spread: DMat3::ZERO,
            radius: 0.0,
        };
        let centroid = hull.centre();
        Ok((hull, centroid))
    }

    /// A box of half extents `half`.
    pub fn cuboid(half: DVec3) -> Self {
        let corners: Vec<DVec3> = (0..8)
            .map(|c| {
                let s = |bit: usize| if c & bit == 0 { -1.0 } else { 1.0 };
                half * DVec3::new(s(1), s(2), s(4))
            })
            .collect();
        Self::new(&corners).expect("a box has volume").0
    }

    /// The same hull about `origin` (in its frame) instead of its centroid: for a body whose
    /// mass is not spread evenly through its shape, its node at its centre of mass (a felled
    /// tree, its crown's mass above its stem's hull). Its `inertia` stays about the centroid.
    pub fn about(mut self, origin: DVec3) -> Self {
        for v in &mut self.vertices {
            *v -= origin;
        }
        for face in &mut self.faces {
            face.offset -= face.normal.dot(origin);
            for c in &mut face.rectangle {
                *c -= origin;
            }
        }
        self.radius = self.vertices.iter().map(|v| v.length()).fold(0.0, f64::max);
        self
    }

    /// The corners (m, about the centroid).
    pub fn vertices(&self) -> &[DVec3] {
        &self.vertices
    }

    /// The faces.
    pub fn faces(&self) -> &[Face] {
        &self.faces
    }

    /// The edges.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// The volume (m³).
    pub fn volume(&self) -> f64 {
        self.volume
    }

    /// Radius of a ball about the centroid that contains the hull (m).
    pub fn bounding_radius(&self) -> f64 {
        self.radius
    }

    /// Rotational inertia (kg·m², about the centroid) of a solid hull of mass `mass`.
    pub fn inertia(&self, mass: f64) -> DMat3 {
        let s = self.spread;
        (DMat3::IDENTITY * (s.x_axis.x + s.y_axis.y + s.z_axis.z) - s) * mass
    }

    /// The corner furthest along `direction`.
    pub fn support(&self, direction: DVec3) -> usize {
        let mut best = (0, f64::NEG_INFINITY);
        for (i, v) in self.vertices.iter().enumerate() {
            let d = v.dot(direction);
            if d > best.1 {
                best = (i, d);
            }
        }
        best.0
    }

    /// The corners of face `f`, in order around it.
    pub fn ring(&self, f: usize) -> impl Iterator<Item = DVec3> + '_ {
        self.faces[f].ring.iter().map(|&i| self.vertices[i])
    }

    /// Works out the volume and the spread about the centroid, moves the hull onto
    /// its centroid, and returns where that was.
    fn centre(&mut self) -> DVec3 {
        let (volume, centroid, spread) = mass_props(&self.vertices, &self.faces);
        self.volume = volume;
        self.spread = spread;
        for v in &mut self.vertices {
            *v -= centroid;
        }
        for face in &mut self.faces {
            face.offset -= face.normal.dot(centroid);
            let ring: Vec<DVec3> = face.ring.iter().map(|&v| self.vertices[v]).collect();
            face.rectangle = rectangle(&ring, face.normal);
        }
        self.radius = self.vertices.iter().map(|v| v.length()).fold(0.0, f64::max);
        centroid
    }
}

/// Volume (m³), centroid (m) and spread about the centroid (m²) of the solid the
/// faces enclose: fans of tetrahedra from the mean of the corners (an inner point
/// of a convex hull). The one formula both [`Hull::new`] (via `centre`) and decode
/// validation (`sound`) use, so a stored volume/spread can be checked against the
/// corners exactly as built values were computed.
fn mass_props(vertices: &[DVec3], faces: &[Face]) -> (f64, DVec3, DMat3) {
    #[allow(clippy::cast_precision_loss)] // a few corners
    let inner = vertices.iter().sum::<DVec3>() / vertices.len() as f64;
    let (mut volume, mut moment, mut second) = (0.0, DVec3::ZERO, DMat3::ZERO);
    let outer = |v: DVec3| DMat3::from_cols(v * v.x, v * v.y, v * v.z);
    for face in faces {
        let p = |k: usize| vertices[face.ring[k]] - inner;
        for k in 1..face.ring.len() - 1 {
            let (a, b, c) = (p(0), p(k), p(k + 1));
            let det = a.dot(b.cross(c));
            volume += det / 6.0;
            moment += (a + b + c) * (det / 24.0);
            // ∫ x·xᵀ over the tetrahedron (0, a, b, c).
            second += (outer(a) + outer(b) + outer(c) + outer(a + b + c)) * (det / 120.0);
        }
    }
    let offset = moment / volume;
    let centroid = inner + offset;
    let spread = (second - outer(offset) * volume) * (1.0 / volume);
    (volume, centroid, spread)
}

impl creeer_math::codec::Encode for Hull {
    fn encode(&self, w: &mut creeer_math::codec::Writer) {
        w.put(&self.vertices);
        w.varint(self.faces.len() as u64);
        for f in &self.faces {
            w.put(&f.normal);
            w.f64(f.offset);
            w.put(&f.ring);
            for c in f.rectangle {
                w.put(&c);
            }
        }
        w.varint(self.edges.len() as u64);
        for e in &self.edges {
            w.put(&e.ends[0]);
            w.put(&e.ends[1]);
            w.put(&e.faces[0]);
            w.put(&e.faces[1]);
        }
        w.f64(self.volume);
        w.put(&self.spread);
        w.f64(self.radius);
    }
}

/// Whether decoded hull data is geometrically a hull as [`Hull::new`] builds them:
/// unit outward normals, distinct coplanar CCW rings, a sound face rectangle, edges
/// matching the rings, and radius/spread/volume agreeing with the corners. A corrupt
/// or hand-edited save must be refused here, never stepped (a zero normal would lose
/// the contact exactly when the hulls penetrate; a negative radius would never be
/// pair-tested at all). Tolerances are loose beside the exactness of built hulls.
fn sound(
    vertices: &[DVec3],
    faces: &[Face],
    edges: &[Edge],
    volume: f64,
    spread: DMat3,
    radius: f64,
) -> bool {
    // Sizes a save may hold (as `structure/save.rs` bounds its numbers).
    if vertices.iter().any(|v| v.abs().max_element() > 1e18) {
        return false;
    }
    let radius_calc = vertices.iter().map(|v| v.length()).fold(0.0, f64::max);
    let scale = radius_calc.max(1e-30);
    let tol = 1e-6 * scale;
    if radius < 0.0 || (radius - radius_calc).abs() > tol {
        return false;
    }
    // The hull lies in its bounding ball: no volume larger than the ball's.
    if volume > 4.19 * radius_calc * radius_calc * radius_calc * (1.0 + 1e-6) {
        return false;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = vertices.iter().sum::<DVec3>() / vertices.len() as f64;
    // Every directed ring edge appears once, with its reverse: a closed surface.
    let mut directed = std::collections::HashSet::new();
    for face in faces {
        for k in 0..face.ring.len() {
            if !directed.insert((face.ring[k], face.ring[(k + 1) % face.ring.len()])) {
                return false;
            }
        }
    }
    if directed.iter().any(|&(a, b)| !directed.contains(&(b, a))) {
        return false;
    }
    // The stored edges are the rings' edges (either order).
    let mut recomputed = super::hull_build::edges(faces);
    let mut stored = edges.to_vec();
    let key = |e: &Edge| (e.ends, e.faces);
    recomputed.sort_by_key(key);
    stored.sort_by_key(key);
    if recomputed != stored {
        return false;
    }
    for face in faces {
        let n = face.normal;
        if (n.length() - 1.0).abs() > 1e-6 {
            return false;
        }
        let ring: Vec<DVec3> = face.ring.iter().map(|&i| vertices[i]).collect();
        let len = ring.len();
        let mut distinct: Vec<usize> = face.ring.clone();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct.len() != len {
            return false;
        }
        let mut newell = DVec3::ZERO;
        for k in 0..len {
            let (a, b, c) = (ring[k], ring[(k + 1) % len], ring[(k + 2) % len]);
            if a == b || (n.dot(a) - face.offset).abs() > tol || n.dot(a - mean) <= 0.0 {
                return false;
            }
            // Convex and counter-clockwise seen from outside.
            if (b - a).cross(c - b).dot(n) <= 0.0 {
                return false;
            }
            newell += a.cross(b);
        }
        if newell.dot(n) <= 0.0 {
            return false;
        }
        // The face rectangle: a non-degenerate rectangle in the face plane, its
        // fourth corner closing the parallelogram of the other three.
        let [c0, c1, c2, c3] = face.rectangle;
        let (u, v) = (c1 - c0, c3 - c0);
        if u.length() <= 1e-9 * scale
            || v.length() <= 1e-9 * scale
            || u.dot(v).abs() > 1e-6 * u.length() * v.length()
            || (c2 - (c1 + c3 - c0)).length() > tol
            || face
                .rectangle
                .iter()
                .any(|&c| (n.dot(c) - face.offset).abs() > tol)
        {
            return false;
        }
    }
    // Volume and spread agree with the corners: recomputed with the very fan
    // `Hull::new` builds them by (`mass_props`), in this frame (both are
    // translation-invariant about the recomputed centroid). Tolerances are
    // relative 1e-6, loose beside built-hull exactness (the recompute differs
    // from the stored values only by the centroid shift's rounding), a floor of
    // 1e-9·scale² for spread entries that are legitimately near zero.
    let (volume_calc, _, spread_calc) = mass_props(vertices, faces);
    if !(volume_calc > 0.0) || (volume - volume_calc).abs() > 1e-6 * volume_calc {
        return false;
    }
    let spread_mag = spread_calc
        .to_cols_array()
        .iter()
        .fold(0.0_f64, |m, &x| m.max(x.abs()));
    let spread_tol = 1e-6 * spread_mag + 1e-9 * scale * scale;
    if (spread - spread_calc)
        .to_cols_array()
        .iter()
        .any(|d| !(d.abs() <= spread_tol))
    {
        return false;
    }
    // The spread (∫x·xᵀdV/V about the centroid) is symmetric positive-definite:
    // symmetric, with Sylvester's minors positive (within rounding).
    let s = spread;
    let smax = s
        .to_cols_array()
        .iter()
        .fold(0.0_f64, |m, &x| m.max(x.abs()));
    let sym = (s.x_axis.y - s.y_axis.x).abs() <= 1e-9 * (1.0 + smax)
        && (s.x_axis.z - s.z_axis.x).abs() <= 1e-9 * (1.0 + smax)
        && (s.y_axis.z - s.z_axis.y).abs() <= 1e-9 * (1.0 + smax);
    let minor2 = s.x_axis.x * s.y_axis.y - s.x_axis.y * s.y_axis.x;
    sym && s.x_axis.x + s.y_axis.y + s.z_axis.z > 0.0
        && s.x_axis.x >= -1e-9 * (1.0 + smax)
        && minor2 >= -1e-9 * (1.0 + smax) * (1.0 + smax)
        && s.determinant() > 0.0
}

impl creeer_math::codec::Decode for Hull {
    fn decode(
        r: &mut creeer_math::codec::Reader<'_>,
    ) -> Result<Self, creeer_math::codec::DecodeError> {
        let vertices: Vec<DVec3> = r.get()?;
        let faces = (0..r.count(8)?)
            .map(|_| {
                Ok(Face {
                    normal: r.get()?,
                    offset: r.finite()?,
                    ring: r.get()?,
                    rectangle: [r.get()?, r.get()?, r.get()?, r.get()?],
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let edges = (0..r.count(4)?)
            .map(|_| {
                Ok(Edge {
                    ends: [r.get()?, r.get()?],
                    faces: [r.get()?, r.get()?],
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (volume, spread, radius) = (r.finite()?, r.get()?, r.finite()?);
        let n = vertices.len();
        let corners_ok = faces
            .iter()
            .all(|f| f.ring.len() >= 3 && f.ring.iter().all(|&i| i < n));
        let edges_ok = edges
            .iter()
            .all(|e| e.ends.iter().all(|&i| i < n) && e.faces.iter().all(|&f| f < faces.len()));
        if n < 4
            || faces.len() < 4
            || !corners_ok
            || !edges_ok
            || volume <= 0.0
            || !sound(&vertices, &faces, &edges, volume, spread, radius)
        {
            return Err(r.error("not a hull"));
        }
        Ok(Self {
            vertices,
            faces,
            edges,
            volume,
            spread,
            radius,
        })
    }
}
