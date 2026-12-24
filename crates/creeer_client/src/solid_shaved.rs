//! Where an edge has been over the wood (`creeer_sim::solid::Shaved`, ADR-0130, ADR-0137): the
//! face as it is now, at its true depth everywhere. What is left of the face stands as it was;
//! every strip is a floor as deep as the edge went, with a wall up to what stands beside it. All
//! of it is the same wood with the same grain (`push`, the cut face's own way of drawing it).

use crate::solid_marks::MARK_OFFSET_M;
use creeer_math::glam::DVec3;
use creeer_sim::solid::{ConvexCell, ConvexFace, Shaved};

/// How squarely a strip lies on its face (cosine), and how far off it (m).
const FLAT: f64 = 0.999_999;
const NEAR: f64 = 2.0e-6;
/// A piece smaller than this is left out (m2: a tenth of a millimetre square), and levels nearer
/// than this are one (m).
const LEAST: f64 = 1e-8;
const LEVEL: f64 = 1e-6;
/// Under the pieces the wood goes on, this far below the deepest (m): between two that do not
/// meet to the last bit nothing else shows.
const BACKED: f64 = 2e-5;
/// More pieces than this of one floor, and it is drawn whole.
const MOST: usize = 400;

/// A piece of a shaved face: its corners (the solid's frame), the way it faces, and whether the
/// edge has been there.
pub(crate) struct Piece {
    pub ring: Vec<DVec3>,
    pub normal: DVec3,
    pub fresh: bool,
}

impl Piece {
    /// The way it is lit from: a wall is under a pixel high, and a knife leaves its foot round,
    /// so it is lit nearly as the face is (as upright, and halfway too, it was black dashes).
    pub fn lit(&self, face: DVec3) -> DVec3 {
        (self.normal * 0.4 + face).normalize_or(face)
    }
}

/// One side of a convex ring on the face: the way in from it, and where it lies along that (m).
struct Side {
    inward: DVec3,
    at: f64,
}

impl Side {
    /// How far within it `p` is (m; less than nothing: beyond it).
    fn within(&self, p: DVec3) -> f64 {
        self.inward.dot(p) - self.at
    }
}

/// The sides of the convex `ring`, seen from `n`.
fn sides(ring: &[DVec3], n: DVec3) -> Vec<Side> {
    (0..ring.len())
        .filter_map(|k| {
            let inward = n
                .cross(ring[(k + 1) % ring.len()] - ring[k])
                .try_normalize()?;
            let at = inward.dot(ring[k]);
            Some(Side { inward, at })
        })
        .collect()
}

/// Where the edge has been, so deep: a floor.
struct Floor {
    deep: f64,
    ring: Vec<DVec3>,
    sides: Vec<Side>,
}

/// The strips of `strips` that lie on `face`.
pub(crate) fn on_face<'a>(strips: &'a [Shaved], face: &ConvexFace) -> Vec<&'a Shaved> {
    (strips.iter())
        .filter(|s| {
            let normal = (s.to - s.from).cross(s.half).normalize_or_zero();
            normal.dot(face.normal).abs() > FLAT
                && (face.normal.dot(s.to) - face.offset).abs() < NEAR
        })
        .collect()
}

/// `face` of `cell` with `strips` shaved off it, in pieces. (Of bark, drawn as one round, only
/// where the edge has been, a hair off it.)
pub(crate) fn pieces(
    cell: &ConvexCell,
    face: &ConvexFace,
    strips: &[&Shaved],
    bark: bool,
) -> Vec<Piece> {
    let n = face.normal;
    let ring: Vec<DVec3> = face.ring.iter().map(|k| cell.vertices[*k]).collect();
    let face_sides = sides(&ring, n);
    let mut floors: Vec<Floor> = (strips.iter())
        .map(|s| {
            let mut quad: Vec<DVec3> = [
                s.from - s.half,
                s.to - s.half,
                s.to + s.half,
                s.from + s.half,
            ]
            .map(|p| p + n * (face.offset - n.dot(p)))
            .to_vec();
            if area(&quad).dot(n) < 0.0 {
                quad.reverse();
            }
            let deep = if bark { -MARK_OFFSET_M } else { s.depth };
            let ring = cut_to(quad, &face_sides);
            Floor {
                deep,
                sides: sides(&ring, n),
                ring,
            }
        })
        .filter(|f| area(&f.ring).length() > LEAST)
        .collect();
    // The deepest first: it is seen whole, the others where it is not.
    floors.sort_by(|a, b| b.deep.total_cmp(&a.deep));
    let deepest = floors.first().map_or(0.0, |f| f.deep);
    let mut out = vec![Piece {
        ring: at(&ring, n, deepest + BACKED),
        normal: n,
        fresh: false,
    }];
    let level = |k: usize| floors.get(k).map_or((0.0, &ring), |f| (f.deep, &f.ring));
    for k in 0..=floors.len() {
        let (deep, whole) = level(k);
        let mut left = vec![whole.clone()];
        for over in floors[..k].iter().filter(|f| !beyond(whole, &f.sides)) {
            let mut rest = Vec::with_capacity(left.len() + 4);
            for p in left {
                if beyond(&p, &over.sides) {
                    rest.push(p);
                } else {
                    rest.extend(without(&p, &over.sides));
                }
            }
            left = rest;
            if left.len() > MOST {
                left = vec![whole.clone()];
                break;
            }
        }
        out.extend(left.iter().map(|p| Piece {
            ring: at(p, n, deep),
            normal: n,
            fresh: k < floors.len(),
        }));
        if k < floors.len() {
            walls(&mut out, &floors, k, &face_sides, n);
        }
    }
    if bark {
        out.retain(|p| p.fresh);
    }
    out
}

/// The walls about floor `k`, up to what stands beside it.
fn walls(out: &mut Vec<Piece>, floors: &[Floor], k: usize, face: &[Side], n: DVec3) {
    let Floor { deep, ring, .. } = &floors[k];
    let near: Vec<&Floor> = (floors.iter().enumerate())
        .filter(|(i, f)| *i == k || !beyond(ring, &f.sides))
        .map(|(_, f)| f)
        .collect();
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let Some(inward) = n.cross(b - a).try_normalize() else {
            continue;
        };
        // Just inside it this floor must be the one seen, just outside something higher.
        let aside = inward * 1e-6;
        let mut breaks = vec![0.0, 1.0];
        for other in near.iter().filter(|f| !std::ptr::eq(**f, &floors[k])) {
            for off in [aside, -aside] {
                breaks.extend(span(a + off, b + off, &other.sides).into_iter().flatten());
            }
        }
        breaks.sort_by(f64::total_cmp);
        for w in breaks.windows(2) {
            if (w[1] - w[0]) * (b - a).length() < 1e-6 {
                continue;
            }
            let mid = a + (b - a) * (0.5 * (w[0] + w[1]));
            let lies = |p: DVec3| {
                (near.iter())
                    .find(|f| holds(&f.sides, p))
                    .map_or(0.0, |f| f.deep)
            };
            let (inside, outside) = (lies(mid + aside), lies(mid - aside));
            if inside > deep + LEVEL || outside > deep - LEVEL || !holds(face, mid - aside) {
                continue;
            }
            let (p, q) = (a + (b - a) * w[0], a + (b - a) * w[1]);
            out.push(Piece {
                ring: vec![
                    q - n * *deep,
                    p - n * *deep,
                    p - n * outside,
                    q - n * outside,
                ],
                normal: inward,
                fresh: true,
            });
        }
    }
}

fn at(ring: &[DVec3], n: DVec3, deep: f64) -> Vec<DVec3> {
    ring.iter().map(|p| *p - n * deep).collect()
}

/// A flat ring's area, along the way it is seen counter-clockwise from (m2).
fn area(ring: &[DVec3]) -> DVec3 {
    let Some(first) = ring.first() else {
        return DVec3::ZERO;
    };
    (ring.windows(2))
        .map(|w| (w[0] - *first).cross(w[1] - *first) * 0.5)
        .sum()
}

/// Whether what lies within `sides` holds `p`.
fn holds(sides: &[Side], p: DVec3) -> bool {
    !sides.is_empty() && sides.iter().all(|s| s.within(p) >= 0.0)
}

/// Whether all of `ring` is beyond one of `sides`. (Not touching it: what stands beside a floor
/// counts for its walls.)
fn beyond(ring: &[DVec3], sides: &[Side]) -> bool {
    (sides.iter()).any(|s| ring.iter().all(|p| s.within(*p) < -1e-9))
}

/// The shares of the line from `a` to `b` at which it goes into and out of `sides`.
fn span(a: DVec3, b: DVec3, sides: &[Side]) -> Option<[f64; 2]> {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for s in sides {
        let (off, by) = (s.within(a), s.inward.dot(b - a));
        if by.abs() < 1e-15 {
            if off < 0.0 {
                return None;
            }
        } else if by > 0.0 {
            from = from.max(-off / by);
        } else {
            to = to.min(-off / by);
        }
    }
    (to > from).then_some([from, to])
}

/// The part of `ring` within `side`, and the part beyond it.
fn split(ring: &[DVec3], side: &Side) -> (Vec<DVec3>, Vec<DVec3>) {
    let (mut inner, mut beyond) = (Vec::with_capacity(8), Vec::with_capacity(8));
    for (k, &p) in ring.iter().enumerate() {
        let q = ring[(k + 1) % ring.len()];
        let (dp, dq) = (side.within(p), side.within(q));
        if dp >= 0.0 {
            inner.push(p);
        }
        if dp <= 0.0 {
            beyond.push(p);
        }
        if (dp > 0.0 && dq < 0.0) || (dp < 0.0 && dq > 0.0) {
            let cross = p + (q - p) * (dp / (dp - dq));
            inner.push(cross);
            beyond.push(cross);
        }
    }
    (inner, beyond)
}

/// `ring` cut to what lies within `sides`.
fn cut_to(ring: Vec<DVec3>, sides: &[Side]) -> Vec<DVec3> {
    sides.iter().fold(ring, |ring, side| split(&ring, side).0)
}

/// `ring` without what lies within `sides`: convex pieces.
fn without(ring: &[DVec3], sides: &[Side]) -> Vec<Vec<DVec3>> {
    let mut pieces = Vec::new();
    let mut left = ring.to_vec();
    for side in sides {
        if left.iter().all(|p| side.within(*p) >= 0.0) {
            continue;
        }
        let (inner, beyond) = split(&left, side);
        if area(&beyond).length() > LEAST {
            pieces.push(beyond);
        }
        left = inner;
        if area(&left).length() <= LEAST {
            // They do not meet: it stays whole.
            return vec![ring.to_vec()];
        }
    }
    pieces
}

/// How far below its face what is drawn at `a` and `b` of the face `normal` lies (m): on the
/// wood as it is, a hair off it.
pub(crate) fn lies(strips: &[Shaved], normal: DVec3, a: DVec3, b: DVec3) -> f64 {
    let offset = normal.dot(a);
    [a, (a + b) * 0.5, b]
        .into_iter()
        .map(|p| {
            (strips.iter())
                .filter(|s| s.on(normal, offset) && s.covers(p))
                .map(|s| s.depth)
                .fold(0.0, f64::max)
        })
        .fold(f64::MAX, f64::min)
        - MARK_OFFSET_M
}

#[cfg(test)]
#[path = "solid_shaved_tests.rs"]
mod tests;
