//! P4 drivetrain island discovery and [`creeer_mech::Drivetrain`] assembly (G3.1, ADR-0045).
//! Rebuilt when mechanical topology changes (`dirty == true`) or when a member host has
//! moved relative to its island-mates since the rebuild (poses are stamped per island),
//! preserving shaft angular speeds and handling jammed cyclic gear meshes safely without
//! singular constraints.

use super::topology_build::{build_island, collect_edges, elem_keys_for};
use super::types::{BeltLink, ElemKey, ElemState, MechId, MechPart, MountHost};
use creeer_math::glam::DVec3;
use creeer_mech::{Drivetrain, Node};
use std::collections::{BTreeMap, BTreeSet};

/// Max centre-to-centre tolerance for two spur gears to auto-mesh (m).
pub(super) const GEAR_MESH_TOL: f64 = 0.035;
/// Max axial offset between two meshing spur gears (m).
pub(super) const GEAR_AXIAL_TOL: f64 = 0.10;
/// Max end-to-end distance for two coaxial axles to couple automatically (m).
pub(super) const COAXIAL_GAP_TOL: f64 = 0.10;
/// Minimum |dot| between two shaft axes to count as parallel/coaxial (~10°).
pub(super) const PARALLEL_DOT: f64 = 0.985;
/// Default bearing viscous damping (N·m·s/rad) and dry Coulomb friction (N·m).
pub(super) const BEARING_VISCOUS: f64 = 0.03;
pub(super) const BEARING_COULOMB: f64 = 0.12;
/// Holding torque of an engaged ratchet/feathering brake or jammed cyclic mesh (N·m).
pub(super) const BRAKE_CAPACITY: f64 = 4_000.0;
/// Compliant shaft coupling torsional stiffness (N·m/rad) and damping (N·m·s/rad).
pub(super) const SHAFT_STIFFNESS: f64 = 6_000.0;
pub(super) const SHAFT_DAMPING: f64 = 60.0;
/// A meshing gear pair's backlash play (rad, at the driven gear).
pub(super) const GEAR_BACKLASH: f64 = 0.01;
/// A belt link's forward efficiency: the driven pulley receives this share
/// of the driving pulley's (capacity-limited) torque; the rest is slip heat.
pub(super) const BELT_EFFICIENCY: f64 = 0.94;

/// One solved connected component of shafts.
#[derive(Clone, Debug)]
pub(super) struct Island {
    pub(super) drivetrain: Drivetrain,
    pub(super) axle_node: BTreeMap<MechId, Node>,
    pub(super) axle_brake: BTreeMap<MechId, usize>,
    pub(super) belt_elem: BTreeMap<u32, usize>,
    pub(super) host: MountHost,
    /// Stable key of each drivetrain element, by element index: rebuilds and saves
    /// carry twist/grip/carried/flow over by key (mech #5).
    pub(super) elem_keys: Vec<ElemKey>,
    /// Member poses at rebuild, absolute `(pos, axis)` per axle. A host moving relative
    /// to its mates (or, for a lone axle, anywhere at all) changes these and forces a
    /// rebuild, so belts/gears follow the hosts instead of poses at some past edit (#3).
    pub(super) stamp: BTreeMap<MechId, (DVec3, DVec3)>,
}

/// Whether any member axle's pose has drifted from the island's rebuild stamp by more
/// than the mesh tolerances care about (1 mm, or an axis turned by ~0.08°).
pub(super) fn poses_stale(island: &Island, parts: &BTreeMap<MechId, MechPart>) -> bool {
    let Some((&anchor, &(anchor_built, _))) = island.stamp.first_key_value() else {
        return false;
    };
    let Some(anchor_now) = parts.get(&anchor).map(|p| p.world_pos) else {
        return true;
    };
    for (&id, &(built, axis)) in &island.stamp {
        let Some(p) = parts.get(&id) else {
            return true;
        };
        // Multi-axle: drift relative to the anchor mate (a rigid island carried
        // together is not stale). Lone axle: absolute move (it may have slid into
        // mesh with a neighbouring island).
        let drift = if island.stamp.len() == 1 {
            p.world_pos - built
        } else {
            (p.world_pos - anchor_now) - (built - anchor_built)
        };
        if drift.length_squared() > 1e-6 || p.world_axis.dot(axis) < 0.999_999 {
            return true;
        }
    }
    false
}

/// The live element state of built islands, by [`ElemKey`], for the next rebuild or a save.
pub(super) fn island_states<'a>(islands: impl Iterator<Item = &'a Island>) -> Vec<ElemState> {
    let mut out = Vec::new();
    for island in islands {
        for (i, &key) in island.elem_keys.iter().enumerate() {
            out.push(ElemState {
                key,
                twist: island.drivetrain.twist(i),
                carried: island.drivetrain.carried(i),
                grip: island.drivetrain.grip(i),
                flow: island.drivetrain.flow(i),
            });
        }
    }
    out
}

/// Discovers connected shaft islands and builds their [`Drivetrain`]s, preserving current
/// speeds and every element's twist/grip state matched by [`ElemKey`] from `old` (the
/// islands being replaced) and `pending` (state restored from a save).
pub(super) fn rebuild_islands(
    parts: &BTreeMap<MechId, MechPart>,
    belts: &BTreeMap<u32, BeltLink>,
    old: Vec<Island>,
    pending: &[ElemState],
    reuse_unchanged: bool,
) -> (Vec<Island>, usize) {
    // Previous islands by their (sorted) axle set, for reuse below: a
    // component whose axles, elements and poses are unchanged keeps its
    // island (and drivetrain state) instead of being rebuilt fresh.
    let mut by_axles: BTreeMap<Vec<MechId>, Island> = old
        .into_iter()
        .map(|i| (i.axle_node.keys().copied().collect(), i))
        .collect();
    // Carried element state, built lazily at the first fresh build: a
    // motion-triggered rebuild that reuses almost every island must not
    // pay to snapshot all of them first (REVIEW-2 #4). Islands already
    // reused by then are gone from `by_axles`, which is fine: their state
    // travels inside them, and no fresh component can need it (components
    // are disjoint). Pending (restored) state wins over carried state.
    let mut state: Option<BTreeMap<ElemKey, ElemState>> = None;
    let axles: Vec<MechId> = parts
        .values()
        .filter(|p| p.kind.is_axle())
        .map(|p| p.id)
        .collect();
    if axles.is_empty() {
        return (Vec::new(), 0);
    }
    let mut inertia: BTreeMap<MechId, f64> = BTreeMap::new();
    for p in parts.values() {
        let key = p.axle.unwrap_or(p.id);
        *inertia.entry(key).or_default() += p.kind.inertia();
    }
    let (edges, _) = collect_edges(parts, belts, &axles);
    let mut adj: BTreeMap<MechId, Vec<MechId>> = BTreeMap::new();
    for &id in &axles {
        adj.entry(id).or_default();
    }
    for e in &edges {
        let (a, b) = e.endpoints();
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
    }
    let mut visited = BTreeSet::new();
    let mut islands = Vec::new();
    let mut built = 0usize;
    for &start in &axles {
        if !visited.insert(start) {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![start];
        while let Some(u) = stack.pop() {
            comp.push(u);
            if let Some(nbrs) = adj.get(&u) {
                for &v in nbrs {
                    if visited.insert(v) {
                        stack.push(v);
                    }
                }
            }
        }
        comp.sort_unstable();
        // Reuse the previous island when this rebuild was triggered only by
        // a moved host (never by an edit, and never with restored state
        // pending) and this component's axles, elements and poses are
        // unchanged: the drivetrain inside is already the rebuilt one,
        // state and speeds included. Anything else builds fresh, carrying
        // twist/grip state over by key as before (REVIEW-2 #4).
        let reused = (reuse_unchanged
            && pending.is_empty()
            && by_axles.get(&comp).is_some_and(|prev| {
                !poses_stale(prev, parts) && prev.elem_keys == elem_keys_for(&comp, &edges)
            }))
        .then(|| by_axles.remove(&comp).expect("checked present"));
        match reused {
            Some(prev) => islands.push(prev),
            None => {
                built += 1;
                let state = state.get_or_insert_with(|| {
                    let mut carried: BTreeMap<ElemKey, ElemState> =
                        island_states(by_axles.values())
                            .into_iter()
                            .map(|s| (s.key, s))
                            .collect();
                    for s in pending {
                        carried.insert(s.key, *s);
                    }
                    carried
                });
                islands.push(build_island(parts, &comp, &inertia, &edges, state));
            }
        }
    }
    (islands, built)
}
