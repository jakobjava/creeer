//! Physics collision-hull export for [`super::SolidBody`]: at most
//! [`super::MAX_PHYSICS_HULLS`] hulls, excess cells merged by least volume
//! bloat. Derived data (rule d): the result is cached on the body and
//! dropped with the other caches, never saved.
//!
//! Repeat calls on unchanged cells serve the cached hulls re-`about`ed
//! (a changed `about` is one clone plus a translation per hull, never a
//! rebuild). A cut changes the cell slice, so the derivation runs again —
//! but it reuses each previous group hull whose input point sequence is
//! bit-identical (that is exactly the input `Hull::new` saw, and `Hull::new`
//! is a deterministic function of its input, so reuse is transparent: warm
//! hulls equal a fresh body's hulls bit for bit). The grouping itself is
//! the former greedy least-bloat merge, done with cached group boxes
//! and each group's cheapest partner tracked instead of a full pairwise
//! rescan per merge: the merge sequence (hence the hulls) is the same,
//! the cost is not.

use super::{ConvexCell, MAX_PHYSICS_HULLS, SolidBody};
use creeer_math::glam::DVec3;
use creeer_physics::world::hull::{CellSurface, Hull};
use std::sync::Arc;

/// One derived group hull, centred on its centroid as `Hull::new` left it,
/// with the exact point sequence that produced it.
#[derive(Clone, Debug)]
pub(crate) struct CachedGroup {
    points: Vec<DVec3>,
    hull: Hull,
    centroid: DVec3,
}

/// The droppable hull derivation for one exact cell slice (rule d):
/// the input snapshot it was derived from and its group hulls in
/// derivation order. Keyed by the cells themselves (pointer, then exact
/// contents), not by `revision`: a translation moves cells without
/// bumping the revision, and a cut bumps it every time — neither may
/// serve stale hulls, and a changed slice must still reuse unchanged
/// groups. Excluded from equality like the recipe-cells cache.
#[derive(Clone, Debug)]
pub(crate) struct HullCache {
    cells: Arc<[ConvexCell]>,
    groups: Vec<CachedGroup>,
}

impl SolidBody {
    /// Builds physics collision hulls relative to `about`, strictly obeying [`MAX_PHYSICS_HULLS`].
    pub fn physics_hulls(&self, about: DVec3) -> Vec<Hull> {
        let cells = self.cells();
        if cells.is_empty() {
            return Vec::new();
        }
        // Unchanged slice: serve the cached groups re-abouted.
        {
            let cache = self.hull_cache.borrow();
            if let Some(cached) = &*cache
                && (Arc::ptr_eq(&cached.cells, &cells) || cached.cells == cells)
            {
                return cached
                    .groups
                    .iter()
                    .map(|g| g.hull.clone().about(about - g.centroid))
                    .collect();
            }
        }
        // Changed slice: regroup (fast greedy), reuse hulls whose exact
        // input point sequence survived the cut, rebuild the rest.
        let previous: Vec<CachedGroup> = self
            .hull_cache
            .borrow_mut()
            .take()
            .map_or_else(Vec::new, |c| c.groups);
        let mut built: Vec<CachedGroup> = Vec::new();
        for members in groups_of(&cells) {
            let points: Vec<_> = members
                .iter()
                .flat_map(|&i| cells[i].vertices.iter().copied())
                .collect();
            if let Some(reused) = previous.iter().find(|g| g.points == points) {
                built.push(reused.clone());
            } else if let Ok((hull, centroid)) = Hull::new(&points) {
                built.push(CachedGroup {
                    points,
                    hull,
                    centroid,
                });
            } else {
                continue;
            }
            // Same point cloud need not mean the same cut faces. Derive
            // the mask from the current partition even on hull cache hits.
            let group = built.last_mut().expect("group just built");
            let surfaces = if members.len() > 1 {
                members
                    .into_iter()
                    .map(|i| {
                        let cell = &cells[i];
                        CellSurface::new(
                            &cell.vertices,
                            cell.faces
                                .iter()
                                .map(|f| (f.normal, f.ring.clone()))
                                .collect(),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            group.hull.set_surfaces(surfaces, group.centroid);
        }
        let out: Vec<Hull> = built
            .iter()
            .map(|g| g.hull.clone().about(about - g.centroid))
            .collect();
        *self.hull_cache.borrow_mut() = Some(HullCache {
            cells: cells.clone(),
            groups: built,
        });
        out
    }
}

/// The derivation's groups as cell indices, in hull order: one per cell
/// within the cap, otherwise the least-bloat greedy merge down to it.
fn groups_of(cells: &[ConvexCell]) -> Vec<Vec<usize>> {
    if cells.len() <= MAX_PHYSICS_HULLS {
        return (0..cells.len()).map(|i| vec![i]).collect();
    }
    greedy_groups(cells)
}

/// One live merge group: its member cells (in merge-append order, the
/// order the former rescan concatenated their vertices), box, and volume.
struct MergeGroup {
    members: Vec<usize>,
    lo: DVec3,
    hi: DVec3,
    vol: f64,
}

/// Cache-line ordering key of a pair: least bloat first, then the
/// smallest slot pair — the former full rescan took its first minimum in
/// slot order, so this ordering reproduces its merge sequence exactly.
#[derive(Clone, Copy, PartialEq)]
struct PairKey {
    bloat: f64,
    lo: usize,
    hi: usize,
}

fn key_less(a: PairKey, b: PairKey) -> bool {
    a.bloat.total_cmp(&b.bloat) == std::cmp::Ordering::Less
        || (a.bloat.total_cmp(&b.bloat) == std::cmp::Ordering::Equal && (a.lo, a.hi) < (b.lo, b.hi))
}

/// A group's cheapest partner at some merge round: the partner, its
/// bloat, and the partner's version then (a stale version marks the
/// entry for recomputation).
struct BestPartner {
    key: PairKey,
    partner: usize,
    partner_ver: u32,
}

fn pair_key(groups: &[Option<MergeGroup>], a: usize, b: usize) -> PairKey {
    PairKey {
        bloat: pair_bloat(
            groups[a].as_ref().expect("live group"),
            groups[b].as_ref().expect("live group"),
        ),
        lo: a.min(b),
        hi: a.max(b),
    }
}

fn compute_best(x: usize, groups: &[Option<MergeGroup>], versions: &[u32]) -> BestPartner {
    let mut best: Option<BestPartner> = None;
    for (y, group) in groups.iter().enumerate() {
        if y == x || group.is_none() {
            continue;
        }
        let key = pair_key(groups, x, y);
        if best.as_ref().is_none_or(|cur| key_less(key, cur.key)) {
            best = Some(BestPartner {
                key,
                partner: y,
                partner_ver: versions[y],
            });
        }
    }
    best.expect("at least two live groups while merging")
}

/// The least-bloat greedy merge to [`MAX_PHYSICS_HULLS`] groups, with the
/// same merge sequence as the former O(n³) rescan. Group boxes are
/// cached (a union box is exact min/max over the same vertices), so a
/// pair's bloat is O(1) instead of a vertex scan. Each group caches its
/// cheapest partner; a round takes the least cached key and recomputes
/// only the merged survivor and groups whose cached partner moved or
/// died. That winner is the rescan's global minimum: the least pair
/// always appears in at least one side's fresh cache (the side that
/// merged last recomputes against every live group). Only member indices
/// move during the merges; vertex lists are materialised once at the
/// end, in member order — the identical point sequences the rescan built.
fn greedy_groups(cells: &[ConvexCell]) -> Vec<Vec<usize>> {
    let n = cells.len();
    let mut groups: Vec<Option<MergeGroup>> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
            for &p in &c.vertices {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            Some(MergeGroup {
                members: vec![i],
                lo,
                hi,
                vol: c.volume,
            })
        })
        .collect();
    let mut versions = vec![0u32; n];
    let mut best: Vec<BestPartner> = (0..n)
        .map(|x| compute_best(x, &groups, &versions))
        .collect();
    let mut live = n;
    while live > MAX_PHYSICS_HULLS {
        // Least cached key over live groups, refreshing stale entries.
        let mut winner: Option<PairKey> = None;
        for x in 0..n {
            if groups[x].is_none() {
                continue;
            }
            let stale = groups[best[x].partner].is_none()
                || versions[best[x].partner] != best[x].partner_ver;
            if stale {
                best[x] = compute_best(x, &groups, &versions);
            }
            if winner.is_none_or(|w| key_less(best[x].key, w)) {
                winner = Some(best[x].key);
            }
        }
        let PairKey { lo: a, hi: b, .. } = winner.expect("merges remain");
        let mut other = groups[b].take().expect("winner side live");
        {
            let keep = groups[a].as_mut().expect("winner side live");
            keep.members.append(&mut other.members);
            keep.lo = keep.lo.min(other.lo);
            keep.hi = keep.hi.max(other.hi);
            keep.vol += other.vol;
        }
        versions[a] = versions[a].wrapping_add(1);
        live -= 1;
        best[a] = compute_best(a, &groups, &versions);
    }
    groups.into_iter().flatten().map(|g| g.members).collect()
}

/// Least-bloat score of merging two groups: combined box volume minus
/// their volumes (m³). Same arithmetic as the former `merged_box_volume`.
fn pair_bloat(a: &MergeGroup, b: &MergeGroup) -> f64 {
    let lo = a.lo.min(b.lo);
    let hi = a.hi.max(b.hi);
    let s = (hi - lo).max(DVec3::ZERO);
    s.x * s.y * s.z - (a.vol + b.vol)
}
