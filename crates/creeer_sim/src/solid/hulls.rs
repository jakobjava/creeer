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
        // Greedy pairwise merge minimizing volume bloat until within
        // budget — the same merges the former full-rescan greedy made
        // (bloat from group bounding boxes is bit-identical to bloat
        // from their vertices, and ties break by group order), driven
        // by a lazy heap so a many-cell solid costs ~O(n²) box unions
        // once instead of a full rescan per merge (ADR-00XX perf gate:
        // the rescan measured 40–60 ms a commit at 170 cells).
        let mut groups: std::collections::BTreeMap<u32, Group> = std::collections::BTreeMap::new();
        let mut order: Vec<u32> = Vec::with_capacity(cells.len());
        for (idx, c) in cells.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let id = idx as u32;
            let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
            for &p in &c.vertices {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            groups.insert(
                id,
                Group {
                    verts: c.vertices.clone(),
                    vol: c.volume,
                    lo,
                    hi,
                    ver: 0,
                },
            );
            order.push(id);
        }
        let mut heap = std::collections::BinaryHeap::new();
        for i in 0..order.len() {
            for j in (i + 1)..order.len() {
                heap.push(std::cmp::Reverse(PairKey {
                    bloat: bloat_of(&groups[&order[i]], &groups[&order[j]]),
                    i: order[i],
                    j: order[j],
                    vi: 0,
                    vj: 0,
                }));
            }
        }
        while groups.len() > MAX_PHYSICS_HULLS {
            let Some(std::cmp::Reverse(key)) = heap.pop() else {
                break;
            };
            let (Some(ga), Some(gb)) = (groups.get(&key.i), groups.get(&key.j)) else {
                continue;
            };
            if ga.ver != key.vi || gb.ver != key.vj {
                continue; // stale: a member merged since this pair was priced
            }
            let mut gb = groups.remove(&key.j).expect("priced group");
            let ga = groups.get_mut(&key.i).expect("priced group");
            ga.verts.append(&mut gb.verts);
            ga.vol += gb.vol;
            ga.lo = ga.lo.min(gb.lo);
            ga.hi = ga.hi.max(gb.hi);
            ga.ver += 1;
            order.retain(|&id| id != key.j);
            let merged_id = key.i;
            let others: Vec<u32> = groups
                .keys()
                .copied()
                .filter(|&id| id != merged_id)
                .collect();
            for other in others {
                let (lo_id, hi_id) = (merged_id.min(other), merged_id.max(other));
                heap.push(std::cmp::Reverse(PairKey {
                    bloat: bloat_of(&groups[&lo_id], &groups[&hi_id]),
                    i: lo_id,
                    j: hi_id,
                    vi: groups[&lo_id].ver,
                    vj: groups[&hi_id].ver,
                }));
            }
        }
        order
            .into_iter()
            .filter_map(|id| groups.remove(&id))
            .filter_map(|g| {
                let (hull, centroid) = Hull::new(&g.verts).ok()?;
                Some(hull.about(about - centroid))
            })
            .collect()
    }
}

/// One greedy-merge group: its cells' vertices (for the final hull),
/// summed volume, bounding box (the bloat arithmetic) and a version
/// stamping its heap entries.
struct Group {
    verts: Vec<DVec3>,
    vol: f64,
    lo: DVec3,
    hi: DVec3,
    ver: u32,
}

/// A priced pair in the merge heap: least bloat first, ties by group
/// id (initial cell order), the former scan's first-strictly-less win.
struct PairKey {
    bloat: f64,
    i: u32,
    j: u32,
    vi: u32,
    vj: u32,
}

impl PartialEq for PairKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for PairKey {}

impl PartialOrd for PairKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PairKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.bloat
            .total_cmp(&other.bloat)
            .then_with(|| self.i.cmp(&other.i))
            .then_with(|| self.j.cmp(&other.j))
    }
}

/// Bloat of merging two groups: combined bounding-box volume minus
/// the summed volumes (bit-identical to pricing from the vertices).
fn bloat_of(a: &Group, b: &Group) -> f64 {
    let s = (a.hi.max(b.hi) - a.lo.min(b.lo)).max(DVec3::ZERO);
    s.x * s.y * s.z - (a.vol + b.vol)
}
