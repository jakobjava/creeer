//! Merging hull triangles into flat faces and extracting manifold edges.
//! Split from `hull_build.rs` to stay under the 400-line file limit.

use super::super::hull::{Edge, Face};
use super::Owners;
use creeer_math::glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// The triangles merged into faces, one per plane, without corners on straight edges; the
/// corners in use, renumbered.
pub(in crate::world) fn merge(
    points: &[DVec3],
    triangles: &[[usize; 3]],
    eps: f64,
) -> (Vec<DVec3>, Vec<Face>) {
    // Group triangles that share an edge and lie in one plane (union–find).
    let mut parent: Vec<usize> = (0..triangles.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let normal = |t: &[usize; 3]| {
        let (a, b, c) = (points[t[0]], points[t[1]], points[t[2]]);
        (b - a).cross(c - a).normalize_or_zero()
    };
    let mut owner = Owners::new(points.len());
    owner.rebuild(triangles);
    for (f, t) in triangles.iter().enumerate() {
        let n = normal(t);
        if n == DVec3::ZERO {
            continue;
        }
        for k in 0..3 {
            let Some(g) = owner.get(t[(k + 1) % 3], t[k]) else {
                continue;
            };
            let ng = normal(&triangles[g]);
            let in_plane = ng != DVec3::ZERO
                && triangles[g]
                    .iter()
                    .all(|&v| n.dot(points[v] - points[t[0]]).abs() <= eps)
                && t.iter()
                    .all(|&v| ng.dot(points[v] - points[triangles[g][0]]).abs() <= eps);
            if in_plane {
                let (r, s) = (root(&mut parent, f), root(&mut parent, g));
                parent[r.max(s)] = r.min(s);
            }
        }
    }
    // Each group's boundary: its directed edges whose reverse is not in the group.
    let groups: Vec<usize> = (0..triangles.len()).map(|f| root(&mut parent, f)).collect();
    let roots: Vec<usize> = {
        let mut r = groups.clone();
        r.sort_unstable();
        r.dedup();
        r
    };
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); roots.len()];
    for (f, &r) in groups.iter().enumerate() {
        buckets[roots.binary_search(&r).expect("root listed")].push(f);
    }
    let mut faces = Vec::with_capacity(roots.len());
    for members in buckets {
        let edges: BTreeSet<(usize, usize)> = members
            .iter()
            .flat_map(|&f| {
                let t = triangles[f];
                [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
            })
            .collect();
        let mut next = BTreeMap::new();
        let mut simple = true;
        for &(a, b) in &edges {
            if !edges.contains(&(b, a)) && next.insert(a, b).is_some() {
                simple = false;
                break;
            }
        }
        let n = members
            .iter()
            .map(|&f| {
                let t = triangles[f];
                (points[t[1]] - points[t[0]]).cross(points[t[2]] - points[t[0]])
            })
            .sum::<DVec3>()
            .normalize_or_zero();
        // Keep the merged polygon only if its boundary is one simple cycle with a valid normal;
        // otherwise keep its triangles directly so every half-edge stays matched.
        if simple
            && n != DVec3::ZERO
            && let Some(&first) = next.keys().min()
        {
            let mut ring = Vec::with_capacity(next.len());
            let mut at = first;
            while let Some(&to) = next.get(&at) {
                ring.push(at);
                at = to;
                if at == first || ring.len() > next.len() {
                    break;
                }
            }
            if at == first && ring.len() == next.len() && ring.len() >= 3 {
                faces.push((n, ring));
                continue;
            }
        }
        for f in members {
            let t = triangles[f];
            faces.push((normal(&t), t.to_vec()));
        }
    }
    // Drop a vertex on a straight edge only when it is strictly degree-2 (shared by
    // exactly two faces running opposite across it) and both faces keep >= 3 corners.
    let mut rings: Vec<Vec<usize>> = faces.iter().map(|(_, r)| r.clone()).collect();
    let straight_at = |ring: &[usize], k: usize| {
        let len = ring.len();
        let (p, v, q) = (
            points[ring[(k + len - 1) % len]],
            points[ring[k]],
            points[ring[(k + 1) % len]],
        );
        let d = q - p;
        let dl = d.length();
        dl > 0.0 && (v - p).reject_from_normalized(d / dl).length() <= eps
    };
    let mut inc: Vec<Vec<usize>> = vec![Vec::new(); points.len()];
    for (f, ring) in rings.iter().enumerate() {
        for &v in ring {
            inc[v].push(f);
        }
    }
    for (v, fs) in inc.iter().enumerate() {
        if fs.len() != 2 {
            continue;
        }
        let (f0, f1) = (fs[0], fs[1]);
        if f0 == f1 || rings[f0].len() <= 3 || rings[f1].len() <= 3 {
            continue;
        }
        let (Some(k0), Some(k1)) = (
            rings[f0].iter().position(|&x| x == v),
            rings[f1].iter().position(|&x| x == v),
        ) else {
            continue;
        };
        let (l0, l1) = (rings[f0].len(), rings[f1].len());
        let (p0, q0) = (rings[f0][(k0 + l0 - 1) % l0], rings[f0][(k0 + 1) % l0]);
        let (p1, q1) = (rings[f1][(k1 + l1 - 1) % l1], rings[f1][(k1 + 1) % l1]);
        if p0 == q1 && q0 == p1 && straight_at(&rings[f0], k0) && straight_at(&rings[f1], k1) {
            rings[f0].remove(k0);
            rings[f1].remove(k1);
        }
    }
    let mut used = vec![false; points.len()];
    let mut out = Vec::with_capacity(faces.len());
    for ((n, _), kept) in faces.into_iter().zip(rings) {
        for &v in &kept {
            used[v] = true;
        }
        out.push((n, kept));
    }
    let mut index = vec![usize::MAX; points.len()];
    let mut vertices = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        if used[i] {
            index[i] = vertices.len();
            vertices.push(p);
        }
    }
    let faces = out
        .into_iter()
        .map(|(normal, ring)| {
            let ring: Vec<usize> = ring.into_iter().map(|v| index[v]).collect();
            let offset = ring.iter().map(|&v| normal.dot(vertices[v])).sum::<f64>()
                / f64::from(u32::try_from(ring.len()).expect("a few corners"));
            Face {
                normal,
                offset,
                ring,
                // Once the hull is centred (`Hull::centre`).
                rectangle: [DVec3::ZERO; 4],
            }
        })
        .collect();
    (vertices, faces)
}

/// The edges of `faces`, each once, or `None` if the faces are not a closed manifold.
pub(in crate::world) fn try_edges(faces: &[Face]) -> Option<Vec<Edge>> {
    let mut by_ends = BTreeMap::new();
    for (f, face) in faces.iter().enumerate() {
        let len = face.ring.len();
        if len < 3 {
            return None;
        }
        for k in 0..len {
            let (a, b) = (face.ring[k], face.ring[(k + 1) % len]);
            if a == b || by_ends.insert((a, b), f).is_some() {
                return None;
            }
        }
    }
    let mut edges = Vec::with_capacity(by_ends.len() / 2);
    for (f, face) in faces.iter().enumerate() {
        let len = face.ring.len();
        for k in 0..len {
            let (a, b) = (face.ring[k], face.ring[(k + 1) % len]);
            if a < b {
                let &other = by_ends.get(&(b, a))?;
                if other == f {
                    return None;
                }
                edges.push(Edge {
                    ends: [a, b],
                    faces: [f, other],
                });
            }
        }
    }
    (edges.len() * 2 == by_ends.len()).then_some(edges)
}

/// The edges of `faces`, each once.
pub(in crate::world) fn edges(faces: &[Face]) -> Vec<Edge> {
    try_edges(faces).expect("closed manifold faces")
}
