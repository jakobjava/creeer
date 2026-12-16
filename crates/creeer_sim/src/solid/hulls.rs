//! Physics collision-hull export for [`super::SolidBody`]: hulls follow the
//! shape. Neighbouring cells merge only while the hull covers no more
//! emptiness than a data tolerance (`hulls_merge.rs`, ADR-0119); there is no
//! hull count cap (the cap [`super::MAX_PHYSICS_HULLS`] stays for compounds'
//! pieces). Derived data (rule d): the result is cached on the body and
//! dropped with the other caches, never saved.
//!
//! Repeat calls on unchanged cells serve the cached hulls re-`about`ed
//! (a changed `about` is one clone plus a translation per hull, never a
//! rebuild). A cut changes the cell slice, so the derivation runs again —
//! but it reuses each previous group hull whose input point sequence is
//! bit-identical (that is exactly the input `Hull::new` saw, and `Hull::new`
//! is a deterministic function of its input) and each previous pair
//! evaluation of the merge: warm hulls equal a fresh body's hulls bit for bit.

use super::hulls_merge::{Memo, hull_tolerance, merge_cells};
use super::{ConvexCell, SolidBody};
use creeer_math::glam::DVec3;
use creeer_physics::world::hull::Hull;
use std::collections::HashMap;
use std::sync::Arc;

/// One derived group hull, centred on its centroid as `Hull::new` left it,
/// with the exact point sequence that produced it.
#[derive(Clone, Debug)]
pub(crate) struct CachedGroup {
    key: u64,
    points: Vec<DVec3>,
    hull: Hull,
    centroid: DVec3,
}

/// The droppable hull derivation for one exact cell slice (rule d):
/// the input snapshot it was derived from, its group hulls in derivation
/// order and the merge's pair results. Keyed by the cells themselves
/// (pointer, then exact contents), not by `revision`: a translation moves
/// cells without bumping the revision, and a cut bumps it every time —
/// neither may serve stale hulls, and a changed slice must still reuse
/// unchanged groups. Excluded from equality like the recipe-cells cache.
pub(crate) struct HullCache {
    cells: Arc<[ConvexCell]>,
    groups: Vec<CachedGroup>,
    memo: Memo,
}

impl std::fmt::Debug for HullCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HullCache({} groups)", self.groups.len())
    }
}

impl Clone for HullCache {
    /// A cloned body derives afresh (the pair memo is not worth copying).
    fn clone(&self) -> Self {
        Self {
            cells: self.cells.clone(),
            groups: self.groups.clone(),
            memo: Memo::new(),
        }
    }
}

impl SolidBody {
    /// Builds physics collision hulls relative to `about`: one convex hull per
    /// group of cells whose union is convex to the data tolerance.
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
        // Changed slice: regroup over the previous pair results, reuse hulls
        // whose exact input point sequence survived the cut, build the rest.
        let (previous, old_memo) = self
            .hull_cache
            .borrow_mut()
            .take()
            .map_or_else(|| (Vec::new(), Memo::new()), |c| (c.groups, c.memo));
        let mut by_key: HashMap<u64, CachedGroup> =
            previous.into_iter().map(|g| (g.key, g)).collect();
        let (groups, memo) = merge_cells(&cells, old_memo, hull_tolerance());
        let mut built: Vec<CachedGroup> = Vec::with_capacity(groups.len());
        for g in groups {
            if let Some(reused) = by_key.remove(&g.key).filter(|r| r.points == g.pts) {
                built.push(reused);
            } else if let Some((hull, centroid)) = g.hull {
                built.push(CachedGroup {
                    key: g.key,
                    points: g.pts,
                    hull,
                    centroid,
                });
            } else if let Ok((hull, centroid)) = Hull::new(&g.pts) {
                built.push(CachedGroup {
                    key: g.key,
                    points: g.pts,
                    hull,
                    centroid,
                });
            }
            // A group with no volume drops out, exactly as the former
            // `filter_map` derivation dropped it.
        }
        let out: Vec<Hull> = built
            .iter()
            .map(|g| g.hull.clone().about(about - g.centroid))
            .collect();
        *self.hull_cache.borrow_mut() = Some(HullCache {
            cells: cells.clone(),
            groups: built,
            memo,
        });
        out
    }
}
