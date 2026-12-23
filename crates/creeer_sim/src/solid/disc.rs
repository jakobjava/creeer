//! A thin toothed or plain disc against a solid's cells (ADR-0126): where its rim meets matter
//! it has not removed, and where its two flat faces meet the walls beside it. Exact on the
//! convex cells, so a kerf the disc has cut lets it stand there with no record of the cutting:
//! the solid's own shape is the memory. Pure geometry; any matter, any disc.

use super::{ConvexCell, SolidBody};
use creeer_math::glam::{DVec2, DVec3};

/// A disc in the solid's own frame (m): its centre, unit axis, rim radius and thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub centre: DVec3,
    pub axis: DVec3,
    pub radius: f64,
    pub thickness: f64,
}

/// The matter in the disc's plane nearest its centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RimTouch {
    /// Unit direction from the centre to that matter (zero: the centre itself lies in matter).
    pub into: DVec3,
    /// How far from the centre it is (m); the rim presses on it where this is under the radius.
    pub distance: f64,
    /// The nearest point.
    pub point: DVec3,
    /// A point 1 mm further in towards the matter's middle: a ray from the centre through it
    /// meets the matter even where the nearest point is a bare edge.
    pub within: DVec3,
}

/// A point where matter lies beside one flat face of the disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceTouch {
    pub point: DVec3,
    /// The way the face faces there: the matter is held on this side.
    pub away: DVec3,
    /// Gap between them (m; negative: pressed in).
    pub gap: f64,
    /// The matter's own surface there: its outward normal, and that along it from the origin (m).
    pub wall: (DVec3, f64),
}

/// Everything a disc touches in one solid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscTouch {
    pub rim: Option<RimTouch>,
    pub faces: Vec<FaceTouch>,
}

impl Disc {
    fn basis(&self) -> (DVec3, DVec3) {
        let u = self.axis.any_orthonormal_vector();
        (u, self.axis.cross(u))
    }

    /// The corners of `cell` between the planes `lo` and `hi` along the axis from the centre,
    /// seen along the axis.
    fn between(&self, cell: &ConvexCell, lo: f64, hi: f64, (u, v): (DVec3, DVec3)) -> Vec<DVec2> {
        let flat = |p: DVec3| DVec2::new(p.dot(u), p.dot(v));
        let rel: Vec<(DVec2, f64)> = (cell.vertices.iter())
            .map(|p| (flat(*p - self.centre), (*p - self.centre).dot(self.axis)))
            .collect();
        let mut out: Vec<DVec2> = (rel.iter())
            .filter(|(_, a)| (lo..=hi).contains(a))
            .map(|(p, _)| *p)
            .collect();
        for face in &cell.faces {
            for (k, &i) in face.ring.iter().enumerate() {
                let j = face.ring[(k + 1) % face.ring.len()];
                // (Every edge is shared by two faces: take it once.)
                if i > j {
                    continue;
                }
                let ((p, a), (q, b)) = (rel[i], rel[j]);
                for at in [lo, hi] {
                    if (a - at) * (b - at) < 0.0 {
                        out.push(p + (q - p) * ((at - a) / (b - a)));
                    }
                }
            }
        }
        out
    }

    /// Whether `cell`'s box comes within `reach` of the centre at all.
    fn near(&self, cell: &ConvexCell, reach: f64) -> bool {
        let p = self.centre.clamp(cell.bounds.0, cell.bounds.1);
        (p - self.centre).length_squared() <= reach * reach
    }

    /// The section of `cell` in the plate, if the rim is what meets it: matter that reaches
    /// through the whole plate within the rim, or lies all inside it, or pokes in from one side
    /// further than the rim is pressed into it. Else the plate's side meets it (the shorter way
    /// out), as it does the wall of a kerf it leans on.
    fn before_rim(&self, cell: &ConvexCell, basis: (DVec3, DVec3)) -> Option<Vec<DVec2>> {
        let h = 0.5 * self.thickness;
        let (lo, hi) = self.span(cell);
        let across = (h - lo).min(hi + h);
        if across <= 1e-6 {
            return None;
        }
        let ring = hull(self.between(cell, -h, h, basis));
        if ring.is_empty() {
            return None;
        }
        let inside = lo > -h && hi < h;
        let reaches = |at: f64| {
            let section = hull(self.between(cell, at, at, basis));
            !section.is_empty() && nearest(&section).length() < self.radius
        };
        let met = inside
            || across >= self.radius - nearest(&ring).length()
            || (lo <= -h && hi >= h && reaches(-h) && reaches(h));
        met.then_some(ring)
    }

    /// The least and most of `cell` along the axis from the centre.
    fn span(&self, cell: &ConvexCell) -> (f64, f64) {
        (cell.vertices.iter())
            .map(|p| (*p - self.centre).dot(self.axis))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), a| {
                (lo.min(a), hi.max(a))
            })
    }

    /// What of `solid` lies within `margin` (m) of the disc's rim and faces (at most four points
    /// a face and cell).
    pub fn touch(&self, solid: &SolidBody, margin: f64) -> DiscTouch {
        let h = 0.5 * self.thickness;
        let basis = self.basis();
        let mut out = DiscTouch::default();
        for cell in solid.cells().iter() {
            if !self.near(cell, self.radius + margin + h) {
                continue;
            }
            let (lo, hi) = self.span(cell);
            if lo > h + margin || hi < -h - margin {
                continue;
            }
            if let Some(ring) = self.before_rim(cell, basis) {
                let near = nearest(&ring);
                let distance = near.length();
                if distance <= self.radius + margin
                    && out.rim.as_ref().is_none_or(|r| distance < r.distance)
                {
                    out.rim = Some(self.rim(&ring, near, basis));
                }
                continue;
            }
            let side = if h - lo <= hi + h { 1.0 } else { -1.0 };
            self.side(cell, side, margin, basis, &mut out.faces);
        }
        out
    }

    fn rim(&self, ring: &[DVec2], near: DVec2, (u, v): (DVec3, DVec3)) -> RimTouch {
        #[allow(clippy::cast_precision_loss)] // a few corners
        let middle = ring.iter().copied().sum::<DVec2>() / ring.len() as f64;
        let place = |p: DVec2| self.centre + u * p.x + v * p.y;
        let distance = near.length();
        RimTouch {
            into: if distance > 1e-9 {
                (u * near.x + v * near.y) / distance
            } else {
                DVec3::ZERO
            },
            distance,
            point: place(near),
            within: place(near + (middle - near).clamp_length_max(1e-3)),
        }
    }

    /// The points of `cell` beside the disc's face on `side` of it, within the rim.
    fn side(
        &self,
        cell: &ConvexCell,
        side: f64,
        margin: f64,
        (u, v): (DVec3, DVec3),
        out: &mut Vec<FaceTouch>,
    ) {
        let h = 0.5 * self.thickness;
        let (lo, hi) = if side > 0.0 {
            (-h, h + margin)
        } else {
            (-h - margin, h)
        };
        let ring = hull(self.between(cell, lo, hi, (u, v)));
        let mut points = within(&ring, self.radius);
        if points.len() > 4 {
            let far = |key: fn(&DVec2) -> f64| {
                *(points.iter())
                    .max_by(|a, b| key(a).total_cmp(&key(b)))
                    .expect("some points")
            };
            points = vec![far(|p| p.x), far(|p| -p.x), far(|p| p.y), far(|p| -p.y)];
            points.dedup();
        }
        let away = self.axis * side;
        for p in points {
            let base = self.centre + u * p.x + v * p.y;
            // The cell's surface facing the disc there: the highest of the planes facing it.
            let facing = (cell.faces.iter())
                .filter(|f| f.normal.dot(away) < -1e-9)
                .map(|f| ((f.offset - f.normal.dot(base)) / f.normal.dot(away), f))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let Some((up, face)) = facing else {
                continue;
            };
            let gap = up - h;
            if gap <= margin {
                out.push(FaceTouch {
                    point: base + away * (gap + h),
                    away,
                    gap,
                    wall: (face.normal, face.offset),
                });
            }
        }
    }

    /// The nearest matter along `into` (m from the centre) across the disc's plane, and the
    /// length of matter (m) the rim's teeth lie in when `depth` further in: what they cut.
    pub fn engaged(&self, solid: &SolidBody, into: DVec3, depth: f64) -> Option<(f64, f64)> {
        let h = 0.5 * self.thickness;
        let basis = (into, self.axis.cross(into));
        let rings: Vec<Vec<DVec2>> = (solid.cells().iter())
            .filter(|c| self.near(c, self.radius + depth + h))
            .filter_map(|c| self.before_rim(c, basis))
            .filter(|r| r.len() > 2)
            .collect();
        let floor = (rings.iter())
            .flat_map(|r| within(r, self.radius + depth))
            .map(|p| p.x)
            .fold(f64::INFINITY, f64::min);
        let level = floor + depth;
        let length = (rings.iter())
            .filter_map(|r| chord(r, level))
            .map(|(a, b)| (b.min(self.radius) - a.max(-self.radius)).max(0.0))
            .sum();
        floor.is_finite().then_some((floor, length))
    }
}

/// The convex outline of `points`, counter-clockwise (Andrew's monotone chain).
fn hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| (*a - *b).length_squared() < 1e-18);
    if points.len() < 3 {
        return points;
    }
    let mut out: Vec<DVec2> = Vec::with_capacity(points.len() + 1);
    for pass in 0..2 {
        let start = out.len();
        for k in 0..points.len() {
            let p = points[if pass == 0 { k } else { points.len() - 1 - k }];
            while out.len() >= start + 2 {
                let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
                if (b - a).perp_dot(p - a) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
    }
    out
}

/// The point of the outline `ring` nearest the origin (the origin itself within it).
fn nearest(ring: &[DVec2]) -> DVec2 {
    let mut best = ring[0];
    let mut inside = ring.len() > 2;
    for (k, &a) in ring.iter().enumerate() {
        let e = ring[(k + 1) % ring.len()] - a;
        inside &= e.perp_dot(-a) >= 0.0;
        let t = (-a.dot(e) / e.length_squared().max(1e-30)).clamp(0.0, 1.0);
        let p = a + e * t;
        if p.length_squared() < best.length_squared() {
            best = p;
        }
    }
    if inside { DVec2::ZERO } else { best }
}

/// The corners of `ring` cut to the circle of `radius` about the origin: its corners within
/// it, where its edges cross it, and its point nearest the origin.
fn within(ring: &[DVec2], radius: f64) -> Vec<DVec2> {
    let mut out = Vec::new();
    if ring.is_empty() || nearest(ring).length() > radius {
        return out;
    }
    out.push(nearest(ring));
    for (k, &a) in ring.iter().enumerate() {
        if a.length() <= radius {
            out.push(a);
        }
        let e = ring[(k + 1) % ring.len()] - a;
        let (qa, qb, qc) = (e.dot(e), a.dot(e), a.dot(a) - radius * radius);
        let disc = qb * qb - qa * qc;
        if qa > 1e-18 && disc > 0.0 {
            let root = disc.sqrt();
            for t in [(-qb - root) / qa, (-qb + root) / qa] {
                if (0.0..=1.0).contains(&t) {
                    out.push(a + e * t);
                }
            }
        }
    }
    out
}

/// Where the line x = `level` crosses `ring`: its least and most y.
fn chord(ring: &[DVec2], level: f64) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for (k, &a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        if (a.x - level) * (b.x - level) > 0.0 || (a.x - b.x).abs() < 1e-15 {
            continue;
        }
        let y = a.y + (b.y - a.y) * ((level - a.x) / (b.x - a.x));
        span = Some(span.map_or((y, y), |(lo, hi)| (lo.min(y), hi.max(y))));
    }
    span
}

#[cfg(test)]
#[path = "disc_tests.rs"]
mod tests;
