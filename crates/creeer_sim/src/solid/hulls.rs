//! Physics collision-hull export for [`super::SolidBody`]: at most
//! [`super::MAX_PHYSICS_HULLS`] hulls, excess cells merged by least
//! volume bloat. Derived data, rebuilt per commit (rule d).

use super::{ConvexCell, MAX_PHYSICS_HULLS, SolidBody};
use creeer_math::glam::DVec3;
use creeer_physics::world::hull::Hull;
use std::cell::RefCell;
use std::collections::HashMap;

// Memoized hull builds (ADR-00XX round 1, item 2): unchanged groups'
// hulls are identical across commits, so they are reused. Pure
// memoization of a deterministic function: hits are identical.
// Round 2 (item 6): entries store the full point list and hits
// compare it — the hash is a pre-filter only, never identity.
type HullKey = (u64, u64, usize);
type HullCache = HashMap<HullKey, (Vec<DVec3>, Hull, DVec3)>;

thread_local! {
    static HULL_CACHE: RefCell<HullCache> = RefCell::new(HashMap::new());
}

/// Two independent FNV-1a signatures of a vertex list (order-sensitive).
fn hull_sig(verts: &[DVec3]) -> (u64, u64) {
    fn mix(mut h: u64, v: f64) -> u64 {
        for b in v.to_bits().to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        h
    }
    let (mut a, mut b) = (0xcbf2_9ce4_8422_2325u64, 0x8422_2325_cbf2_9ce4u64);
    for p in verts {
        a = mix(mix(mix(a, p.x), p.y), p.z);
        b = mix(mix(mix(b, p.z), p.y), p.x);
    }
    (a, b)
}

/// `Hull::new(verts)` through the memo (identical hull on a hit).
fn hull_cached(verts: &[DVec3]) -> Option<(Hull, DVec3)> {
    let key = {
        let (a, b) = hull_sig(verts);
        (a, b, verts.len())
    };
    let hit = HULL_CACHE.with(|c| {
        c.borrow()
            .get(&key)
            .filter(|(pts, _, _)| pts.as_slice() == verts)
            .map(|(_, h, cen)| (h.clone(), *cen))
    });
    if let Some(h) = hit {
        return Some(h);
    }
    let built = Hull::new(verts).ok()?;
    HULL_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 8192 {
            c.clear();
        }
        c.insert(key, (verts.to_vec(), built.0.clone(), built.1));
    });
    Some(built)
}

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
                    let (hull, centroid) = hull_cached(&c.vertices)?;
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
                    members: vec![id],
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
            ga.members.append(&mut gb.members);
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
                let pts = boundary_verts(&cells, &g.members);
                let (hull, centroid) = hull_cached(&pts)?;
                Some(hull.about(about - centroid))
            })
            .collect()
    }
}

/// Vertices on the union's boundary faces (every hull vertex of the
/// union lies on one): a face is interior when another member cell
/// carries the opposite coplanar face. Exact-duplicate corners are
/// dropped (first occurrence kept). The hull of this set is the hull
/// of all member vertices — interior corners cannot be extreme.
#[allow(clippy::cast_possible_truncation)] // unit normals, metre offsets ×1e6 fit i64
fn boundary_verts(cells: &[ConvexCell], members: &[u32]) -> Vec<DVec3> {
    type Key = (i64, i64, i64, i64);
    let key = |n: DVec3, off: f64| -> Key {
        (
            (n.x * 1e6).round() as i64,
            (n.y * 1e6).round() as i64,
            (n.z * 1e6).round() as i64,
            (off * 1e6).round() as i64,
        )
    };
    let mut first: HashMap<Key, u32> = HashMap::new();
    for &ci in members {
        for f in &cells[ci as usize].faces {
            first.entry(key(f.normal, f.offset)).or_insert(ci);
        }
    }
    let mut seen: std::collections::HashSet<(u64, u64, u64)> = std::collections::HashSet::new();
    let mut pts = Vec::new();
    for &ci in members {
        let cell = &cells[ci as usize];
        for f in &cell.faces {
            let interior = first
                .get(&key(-f.normal, -f.offset))
                .is_some_and(|&other| other != ci);
            if interior {
                continue;
            }
            for &vi in &f.ring {
                let p = cell.vertices[vi];
                if seen.insert((p.x.to_bits(), p.y.to_bits(), p.z.to_bits())) {
                    pts.push(p);
                }
            }
        }
    }
    pts
}

/// One greedy-merge group: its member cell indices (for the final
/// boundary hull), summed volume, bounding box (the bloat
/// arithmetic) and a version stamping its heap entries.
struct Group {
    members: Vec<u32>,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Round 2 (item 6): two different point sets can never alias to
    /// one cached hull — the stored list is compared on every hit.
    #[test]
    fn different_point_sets_never_return_the_same_cached_hull() {
        let cube = |half: f64| -> Vec<DVec3> {
            (0..8)
                .map(|c| {
                    let s = |bit: usize| if c & bit == 0 { -half } else { half };
                    DVec3::new(s(1), s(2), s(4))
                })
                .collect()
        };
        let small = cube(0.05);
        let big = cube(0.5);
        let (h_small, _) = hull_cached(&small).expect("small hull");
        let (h_big, _) = hull_cached(&big).expect("big hull");
        assert!(
            (h_big.volume() - h_small.volume()).abs() > 0.1,
            "distinct sets keep distinct hulls: {} vs {}",
            h_small.volume(),
            h_big.volume()
        );
        // And the first set still returns its own hull afterwards.
        let (h_again, _) = hull_cached(&small).expect("small hull again");
        assert!((h_again.volume() - h_small.volume()).abs() < 1e-12);
    }
}
