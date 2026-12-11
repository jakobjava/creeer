//! Physics collision-hull export for [`super::SolidBody`]: at most
//! [`super::MAX_PHYSICS_HULLS`] hulls, excess cells merged by least
//! volume bloat. Derived data, rebuilt per commit (rule d).

use super::{MAX_PHYSICS_HULLS, SolidBody};
use creeer_math::glam::DVec3;
use creeer_physics::world::hull::Hull;

impl SolidBody {
    /// Builds physics collision hulls relative to `about`, strictly obeying [`MAX_PHYSICS_HULLS`].
    pub fn physics_hulls(&self, about: DVec3) -> Vec<Hull> {
        let cells = self.cells();
        if cells.is_empty() {
            return Vec::new();
        }
        if cells.len() <= MAX_PHYSICS_HULLS {
            return cells
                .iter()
                .filter_map(|c| {
                    let (hull, centroid) = Hull::new(&c.vertices).ok()?;
                    Some(hull.about(about - centroid))
                })
                .collect();
        }
        // Greedy pairwise convex merge minimizing volume bloat until within budget.
        let mut groups: Vec<(Vec<DVec3>, f64)> = cells
            .iter()
            .map(|c| (c.vertices.clone(), c.volume))
            .collect();
        while groups.len() > MAX_PHYSICS_HULLS {
            let mut best_pair = (0usize, 1usize);
            let mut best_bloat = f64::INFINITY;
            for i in 0..groups.len() {
                for j in (i + 1)..groups.len() {
                    let combined_vol = merged_box_volume(&groups[i].0, &groups[j].0);
                    let bloat = combined_vol - (groups[i].1 + groups[j].1);
                    if bloat < best_bloat {
                        best_bloat = bloat;
                        best_pair = (i, j);
                    }
                }
            }
            let (a, b) = best_pair;
            let (mut verts_b, vol_b) = groups.remove(b);
            groups[a].0.append(&mut verts_b);
            groups[a].1 += vol_b;
        }
        groups
            .into_iter()
            .filter_map(|(pts, _)| {
                let (hull, centroid) = Hull::new(&pts).ok()?;
                Some(hull.about(about - centroid))
            })
            .collect()
    }
}

fn merged_box_volume(a: &[DVec3], b: &[DVec3]) -> f64 {
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for &p in a.iter().chain(b.iter()) {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let s = (hi - lo).max(DVec3::ZERO);
    s.x * s.y * s.z
}
