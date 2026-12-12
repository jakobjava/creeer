//! P4 drivetrain island discovery and [`creeer_mech::Drivetrain`] assembly (G3.1, ADR-0045).
//! Rebuilt when mechanical topology changes (`dirty == true`) or when a member host has
//! moved relative to its island-mates since the rebuild (poses are stamped per island),
//! preserving shaft angular speeds and handling jammed cyclic gear meshes safely without
//! singular constraints.

use super::topology_build::{build_island, collect_edges};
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
pub(super) fn island_states(islands: &[Island]) -> Vec<ElemState> {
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
    old: &[Island],
    pending: &[ElemState],
) -> Vec<Island> {
    let mut state: BTreeMap<ElemKey, ElemState> =
        island_states(old).into_iter().map(|s| (s.key, s)).collect();
    for s in pending {
        state.insert(s.key, *s);
    }
    let axles: Vec<MechId> = parts
        .values()
        .filter(|p| p.kind.is_axle())
        .map(|p| p.id)
        .collect();
    if axles.is_empty() {
        return Vec::new();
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
        islands.push(build_island(parts, &comp, &inertia, &edges, &state));
    }
    islands
}
