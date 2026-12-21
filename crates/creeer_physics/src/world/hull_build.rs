//! Building a hull (`hull.rs`): incremental construction of its triangles, merged into one
//! face per plane.

use super::hull::HullError;
use creeer_math::glam::DVec3;
use std::collections::BTreeMap;

#[path = "hull_build_merge.rs"]
mod hull_build_merge;
pub(super) use hull_build_merge::{edges, merge, try_edges};

/// Directed edges indexed by their starting vertex. Each triangle
/// contributes three entries in face order. Looking up the newest
/// matching edge first retains the old map's last-inserter rule.
struct Owners {
    head: Vec<usize>,
    links: Vec<(usize, usize)>,
}

impl Owners {
    fn new(vertices: usize) -> Self {
        Self {
            head: vec![usize::MAX; vertices],
            links: Vec::new(),
        }
    }

    fn rebuild(&mut self, faces: &[[usize; 3]]) {
        self.head.fill(usize::MAX);
        self.links.clear();
        self.links.reserve(faces.len() * 3);
        for &[a, b, c] in faces {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                let previous = std::mem::replace(&mut self.head[from], self.links.len());
                self.links.push((to, previous));
            }
        }
    }

    fn get(&self, from: usize, to: usize) -> Option<usize> {
        let mut i = self.head[from];
        while let Some(&(end, previous)) = self.links.get(i) {
            if end == to {
                return Some(i / 3);
            }
            i = previous;
        }
        None
    }
}

#[test]
fn edge_owners_keep_the_last_face_and_forget_removed_edges() {
    let mut owners = Owners::new(6);
    owners.rebuild(&[[0, 1, 2], [0, 1, 3], [0, 4, 5], [1, 0, 5]]);
    assert_eq!(owners.get(0, 1), Some(1));
    assert_eq!(owners.get(1, 0), Some(3));
    assert_eq!(owners.get(2, 0), Some(0));
    owners.rebuild(&[[2, 3, 4], [4, 3, 5]]);
    assert_eq!(owners.get(0, 1), None);
    assert_eq!(owners.get(3, 4), Some(0));
    assert_eq!(owners.get(4, 3), Some(1));
}

/// The hull's triangles (corners counter-clockwise seen from outside), by incremental
/// construction.
pub(super) fn triangles(points: &[DVec3], eps: f64) -> Result<Vec<[usize; 3]>, HullError> {
    let start = tetrahedron(points, eps).ok_or(HullError::Flat)?;
    let inside = start.iter().map(|&i| points[i]).sum::<DVec3>() * 0.25;
    let plane = |t: &[usize; 3]| -> Option<(DVec3, f64)> {
        let (a, b, c) = (points[t[0]], points[t[1]], points[t[2]]);
        let n = (b - a).cross(c - a);
        let len = n.length();
        if !(len.is_finite() && len > 0.0) {
            return None;
        }
        let n = n / len;
        let d = n.dot(a);
        (n.is_finite() && d.is_finite()).then_some((n, d))
    };
    let mut faces: Vec<[usize; 3]> = Vec::new();
    for skip in 0..4 {
        let mut t = [0; 3];
        let mut k = 0;
        for (j, &i) in start.iter().enumerate() {
            if j != skip {
                t[k] = i;
                k += 1;
            }
        }
        let (n, d) = plane(&t).ok_or(HullError::Flat)?;
        if n.dot(inside) > d {
            t.swap(1, 2);
        }
        faces.push(t);
    }
    let mut planes: Vec<(DVec3, f64)> = faces
        .iter()
        .map(|t| plane(t).ok_or(HullError::Flat))
        .collect::<Result<_, _>>()?;
    // Scratch for the per-exterior-point edge maps (reused, not rebuilt).
    let mut owner_scratch = Owners::new(points.len());
    let mut seen_scratch: Vec<(usize, usize)> = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        if start.contains(&i) {
            continue;
        }
        // The face `p` sees best, if any lies more than `eps` beyond it:
        // interior points stop here, never building the edge map below.
        let Some((best, height)) = planes
            .iter()
            .map(|(n, d)| n.dot(p) - d)
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            continue;
        };
        if height <= eps {
            continue;
        }
        owner_scratch.rebuild(&faces);
        let mut visible = visible_region(&faces, &planes, &owner_scratch, p, eps, best);
        // Expand `visible` if the horizon has a pinch vertex or a fan triangle
        // is degenerate/inward (near-coplanar vertices along a horizon edge).
        let accepted = loop {
            seen_scratch.clear();
            seen_scratch.extend(visible.iter().flat_map(|&f| {
                let t = faces[f];
                [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
            }));
            seen_scratch.sort_unstable();
            seen_scratch.dedup();
            let mut fan: Vec<[usize; 3]> = Vec::new();
            let mut fan_planes: Vec<(DVec3, f64)> = Vec::new();
            let mut bad_edge: Option<(usize, usize)> = None;
            let mut out_deg: BTreeMap<usize, usize> = BTreeMap::new();
            let mut in_deg: BTreeMap<usize, usize> = BTreeMap::new();
            for &f in &visible {
                let t = faces[f];
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    if seen_scratch.binary_search(&(b, a)).is_err() {
                        *out_deg.entry(a).or_default() += 1;
                        *in_deg.entry(b).or_default() += 1;
                        let tri = [a, b, i];
                        match plane(&tri) {
                            Some((n, d)) if n.dot(inside) < d => {
                                fan.push(tri);
                                fan_planes.push((n, d));
                            }
                            _ if bad_edge.is_none() => bad_edge = Some((b, a)),
                            _ => {}
                        }
                    }
                }
            }
            if bad_edge.is_none()
                && !fan.is_empty()
                && out_deg.values().all(|&c| c == 1)
                && in_deg.values().all(|&c| c == 1)
            {
                break Some((fan, fan_planes));
            }
            let expand = bad_edge
                .and_then(|(b, a)| owner_scratch.get(b, a))
                .or_else(|| {
                    let pinch = out_deg
                        .iter()
                        .find(|&(_, &c)| c > 1)
                        .or_else(|| in_deg.iter().find(|&(_, &c)| c > 1))
                        .map(|(&v, _)| v)?;
                    (0..faces.len()).find(|&f| {
                        visible.binary_search(&f).is_err()
                            && faces[f].contains(&pinch)
                            && planes[f].0.dot(p) - planes[f].1 >= -eps
                    })
                });
            let Some(add) = expand else {
                break None;
            };
            if visible.binary_search(&add).is_ok() || visible.len() + 1 >= faces.len() {
                break None;
            }
            visible.push(add);
            visible.sort_unstable();
        };
        let Some((fan, fan_planes)) = accepted else {
            continue;
        };
        let mut kept = 0;
        for f in 0..faces.len() {
            if visible.binary_search(&f).is_err() {
                faces[kept] = faces[f];
                planes[kept] = planes[f];
                kept += 1;
            }
        }
        faces.truncate(kept);
        planes.truncate(kept);
        faces.extend(fan);
        planes.extend(fan_planes);
    }
    Ok(faces)
}

/// The faces `p` sees (more than `eps` above their planes) that join the one it sees best
/// across edges, sorted. Every face it sees is not enough: with nearly coplanar points (a
/// member's twelve-sided end rings, G2.8's builders) a face within `eps` lay between faces it
/// saw, the horizon was no single loop, and the hull came out with edges of one face only.
fn visible_region(
    faces: &[[usize; 3]],
    planes: &[(DVec3, f64)],
    owner: &Owners,
    p: DVec3,
    eps: f64,
    best: usize,
) -> Vec<usize> {
    let above = |f: usize| planes[f].0.dot(p) - planes[f].1;
    let mut seen = vec![false; faces.len()];
    seen[best] = true;
    let mut stack = vec![best];
    let mut region = Vec::new();
    while let Some(f) = stack.pop() {
        region.push(f);
        let t = faces[f];
        for k in 0..3 {
            if let Some(g) = owner.get(t[(k + 1) % 3], t[k])
                && !seen[g]
                && above(g) > eps
            {
                seen[g] = true;
                stack.push(g);
            }
        }
    }
    region.sort_unstable();
    region
}

/// Four points of `points` spanning a tetrahedron as large as can be found cheaply.
fn tetrahedron(points: &[DVec3], eps: f64) -> Option<[usize; 4]> {
    let furthest = |score: &dyn Fn(DVec3) -> f64| {
        (0..points.len()).max_by(|&a, &b| score(points[a]).total_cmp(&score(points[b])))
    };
    let a = furthest(&|p| -p.x)?;
    let b = furthest(&|p| (p - points[a]).length())?;
    let line = (points[b] - points[a]).normalize_or_zero();
    let off_line = |p: DVec3| (p - points[a]).reject_from_normalized(line).length();
    let c = furthest(&off_line)?;
    let normal = line.cross(points[c] - points[a]).normalize_or_zero();
    let d = furthest(&|p| normal.dot(p - points[a]).abs())?;
    let span = (points[b] - points[a]).length();
    (span > eps && off_line(points[c]) > eps && normal.dot(points[d] - points[a]).abs() > eps)
        .then_some([a, b, c, d])
}

#[cfg(test)]
#[path = "hull_build_tests.rs"]
mod hull_build_tests;
