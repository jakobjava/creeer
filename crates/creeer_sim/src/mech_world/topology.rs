//! P4 drivetrain island discovery and [`creeer_mech::Drivetrain`] assembly (G3.1, ADR-0045).
//! Rebuilt when mechanical topology changes (`dirty == true`) or when a member host has
//! moved relative to its island-mates since the rebuild (poses are stamped per island),
//! preserving shaft angular speeds and handling jammed cyclic gear meshes safely without
//! singular constraints.

use super::topology_build::{build_island, elem_keys_for, gear_ratios_for};
use super::topology_edges::collect_edges;
use super::types::{BeltLink, ElemKey, ElemState, MechId, MechKind, MechPart, MountHost};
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
/// Datum tolerance (m) for crank-slider discovery (g3-gate-mount, research
/// g3-sawmill S2): the slider datum point must sit within this of the pin's
/// plane, the guide line within this of the crank centre, and its distance
/// from the centre along the guide within this of the pitman datum — loose
/// like a gear mesh's centre tolerance, tight enough that an eye-slotted
/// pitman timber is the honest picture.
pub(super) const CRANK_DATUM_TOL: f64 = 0.08;
/// Guide-to-shaft perpendicularity for crank-slider discovery: |guide ·
/// shaft| must not exceed this (the guide lies in the pin's plane).
pub(super) const CRANK_GUIDE_PERP_DOT: f64 = 0.1;

/// One discovered crank-slider drive: crank pin part on `axle`, driving the
/// slider part (its key in `Island::drives`).
#[derive(Clone, Copy, Debug)]
pub(super) struct CrankDrive {
    pub(super) pin: MechId,
    pub(super) axle: MechId,
    pub(super) crank_radius: f64,
    pub(super) pitman_len: f64,
}

/// One solved connected component of shafts.
#[derive(Clone, Debug)]
pub(super) struct Island {
    pub(super) drivetrain: Drivetrain,
    pub(super) axle_node: BTreeMap<MechId, Node>,
    /// Prismatic (slider) nodes by slider part id.
    pub(super) slider_node: BTreeMap<MechId, Node>,
    /// Discovered crank-slider drives, by slider part id.
    pub(super) drives: BTreeMap<MechId, CrankDrive>,
    /// Brake element by owning part id (axle or slider).
    pub(super) node_brake: BTreeMap<MechId, usize>,
    pub(super) belt_elem: BTreeMap<u32, usize>,
    pub(super) host: MountHost,
    /// Stable key of each drivetrain element, by element index: rebuilds and saves
    /// carry twist/grip/carried/flow over by key (mech #5).
    pub(super) elem_keys: Vec<ElemKey>,
    /// Member poses at rebuild, absolute `(pos, axis)` per axle. A host moving relative
    /// to its mates (or, for a lone axle, anywhere at all) changes these and forces a
    /// rebuild, so belts/gears follow the hosts instead of poses at some past edit (#3).
    pub(super) stamp: BTreeMap<MechId, (DVec3, DVec3)>,
    /// Per-axle inertia baked into the drivetrain nodes at build. Reuse after
    /// an edit requires it unchanged: attaching a part to an axle changes its
    /// inertia without changing any element key (audit M3).
    pub(super) inertia: BTreeMap<MechId, f64>,
    /// Gear ratios baked at build, by axle pair. Reuse requires them too:
    /// `ElemKey::Gear` is pair-only, so replacing a gear with different teeth
    /// at the same radius would otherwise reuse the stale ratio (round-1
    /// item 6).
    pub(super) gear_ratios: BTreeMap<(MechId, MechId), f64>,
}

/// Whether any member axle's pose has drifted from the island's rebuild stamp by more
/// than the mesh tolerances care about (1 mm, or an axis turned by ~0.08°).
pub(super) fn poses_stale(island: &Island, parts: &BTreeMap<MechId, MechPart>) -> bool {
    let Some((&anchor, &(anchor_built, anchor_axis_built))) = island.stamp.first_key_value() else {
        return false;
    };
    let Some(anchor_part) = parts.get(&anchor) else {
        return true;
    };
    let (anchor_now, anchor_axis_now) = (anchor_part.world_pos, anchor_part.world_axis);
    for (&id, &(built, axis)) in &island.stamp {
        let Some(p) = parts.get(&id) else {
            return true;
        };
        if island.stamp.len() == 1 {
            // Lone axle: absolute move/turn (it may have slid into mesh with a
            // neighbouring island).
            let drift = p.world_pos - built;
            if drift.length_squared() > 1e-6 || p.world_axis.dot(axis) < 0.999_999 {
                return true;
            }
            continue;
        }
        // Multi-axle: rigid-motion invariants relative to the anchor mate
        // (audit m1), plus pairwise mate distances (round-1 item 3). A rigid
        // island carried *and turned* together keeps every mate distance and
        // projection — while the plain relative vector rotates with the
        // island, which is what made a yawing machine rebuild every tick.
        // Anchor-only invariants miss a mate orbiting the anchor at constant
        // radius (swing arm pivoted at the anchor axle): pairwise distances
        // to the other mates change there, so they are stamped too.
        let rel_now = p.world_pos - anchor_now;
        let rel_built = built - anchor_built;
        let stale = (rel_now.length() - rel_built.length()).abs() > 1e-3
            || (rel_now.dot(anchor_axis_now) - rel_built.dot(anchor_axis_built)).abs() > 1e-3
            || (rel_now.dot(p.world_axis) - rel_built.dot(axis)).abs() > 1e-3
            || (p.world_axis.dot(anchor_axis_now) - axis.dot(anchor_axis_built)).abs() > 1e-6;
        if stale {
            return true;
        }
    }
    // Pairwise mate distances (round-1 item 3): preserved by any rigid
    // carrying/turning of the whole island, broken by any mate moving
    // relative to another — including orbiting the anchor at constant
    // radius, which the anchor invariants above cannot see.
    // Bound (round-2 item 2): O(n²) in island mate count per check, no
    // allocation (the stamp is iterated directly, early return on the
    // first mismatch); measured 0.72 ms at 200 axles (reviewer,
    // 2026-12-13) against the 5 ms worst-tick budget. This is the
    // accepted cost of the orbit catch — anchor invariants alone are
    // O(n) but miss it.
    for (&id_i, &(bi, _)) in &island.stamp {
        let Some(pi) = parts.get(&id_i) else {
            return true;
        };
        let after_i = (std::ops::Bound::Excluded(id_i), std::ops::Bound::Unbounded);
        for (&id_j, &(bj, _)) in island.stamp.range(after_i) {
            let Some(pj) = parts.get(&id_j) else {
                return true;
            };
            if ((pi.world_pos - pj.world_pos).length() - (bi - bj).length()).abs() > 1e-3 {
                return true;
            }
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
    measured: &BTreeMap<MechId, super::gear_link::MeasuredLink>,
    old: Vec<Island>,
    pending: &[ElemState],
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
        // A measured gear contributes its cells' exact bore-axis inertia;
        // every other part keeps its kind's standing sizing.
        *inertia.entry(key).or_default() += measured
            .get(&p.id)
            .map_or_else(|| p.kind.inertia(), |l| l.inertia);
    }
    let (edges, _) = collect_edges(parts, belts, measured, &axles);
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
        // Reuse the previous island whenever this component's axles,
        // elements, poses and baked inertia are unchanged — including on an
        // edit-triggered rebuild (audit M3): an edit elsewhere (mounting an
        // unrelated axle) must not refactor every island in the world. The
        // drivetrain inside is already the rebuilt one, state and speeds
        // included. Anything else builds fresh, carrying twist/grip state
        // over by key as before (REVIEW-2 #4). Restored state pending always
        // builds fresh so it lands by key.
        let comp_inertia: BTreeMap<MechId, f64> = comp
            .iter()
            .map(|&id| (id, inertia.get(&id).copied().unwrap_or(0.0)))
            .collect();
        let reused = (pending.is_empty()
            && by_axles.get(&comp).is_some_and(|prev| {
                !poses_stale(prev, parts)
                    && prev.inertia == comp_inertia
                    && prev.gear_ratios == gear_ratios_for(&comp, &edges)
                    && prev.elem_keys == elem_keys_for(&comp, &edges)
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

/// Pins within `range` cells of `pos` from a bucketed grid (crank discovery:
/// the reach is the slider's pitman datum, so the range follows it).
fn neighbours_in(
    grid: &BTreeMap<(i32, i32, i32), Vec<MechId>>,
    pos: DVec3,
    range: i32,
) -> Vec<MechId> {
    let (x, y, z) = super::topology_edges::cell_of(pos);
    let mut out = Vec::new();
    for dx in -range..=range {
        for dy in -range..=range {
            for dz in -range..=range {
                if let Some(ids) = grid.get(&(x + dx, y + dy, z + dz)) {
                    out.extend(ids.iter().copied());
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether crank pin `pin` (part, on its shaft) sits within datum tolerance
/// of slider `slider`'s frame (g3-gate-mount discovery, like gear mesh):
/// guide ⊥ shaft, datum point within [`CRANK_DATUM_TOL`] of the pin plane,
/// guide line within tolerance of the crank centre, and the centre-to-datum
/// distance along the guide within tolerance of the pitman datum.
fn pin_fits_slider(pin: &MechPart, slider: &MechPart) -> bool {
    let (r, pitman_len) = match (&pin.kind, &slider.kind) {
        (MechKind::CrankPin { offset: r }, MechKind::Slider { pitman_len, .. }) => {
            (*r, *pitman_len)
        }
        _ => return false,
    };
    if !(r > 0.0 && pitman_len > r) {
        return false;
    }
    let (a, s) = (pin.world_axis, slider.world_axis);
    if s.dot(a).abs() > CRANK_GUIDE_PERP_DOT {
        return false;
    }
    // Datum point D (slider pin at mid-stroke) to pin station C (on the shaft).
    let dc = slider.world_pos - pin.world_pos;
    if dc.dot(a).abs() > CRANK_DATUM_TOL {
        return false;
    }
    if (dc.dot(s) - pitman_len).abs() > CRANK_DATUM_TOL {
        return false;
    }
    // Guide line through D along s: the crank centre C must lie on it.
    let lateral = dc - s * dc.dot(s) - a * dc.dot(a);
    lateral.length() <= CRANK_DATUM_TOL
}

/// Discovers crank-slider drives (part 4 of edge collection): pins from the
/// grid, a slider drives only when exactly one pin fits its datum.
pub(super) fn discover_crank_edges(
    parts: &BTreeMap<MechId, MechPart>,
    compared: &mut usize,
) -> Vec<super::topology_build::Edge> {
    use super::topology_build::Edge;
    let pins: Vec<&MechPart> = parts
        .values()
        .filter(|p| matches!(p.kind, MechKind::CrankPin { .. }))
        .collect();
    if pins.is_empty() {
        return Vec::new();
    }
    let mut pin_grid: BTreeMap<(i32, i32, i32), Vec<MechId>> = BTreeMap::new();
    for pin in &pins {
        pin_grid
            .entry(super::topology_edges::cell_of(pin.world_pos))
            .or_default()
            .push(pin.id);
    }
    let mut out = Vec::new();
    for slider in parts
        .values()
        .filter(|p| matches!(p.kind, MechKind::Slider { .. }))
    {
        let MechKind::Slider { pitman_len, .. } = slider.kind else {
            continue;
        };
        #[allow(clippy::cast_possible_truncation)]
        let range = ((pitman_len / super::topology_edges::CELL).ceil() as i32 + 1).max(1);
        let mut fits: Vec<Edge> = Vec::new();
        for pid in neighbours_in(&pin_grid, slider.world_pos, range) {
            *compared += 1;
            let (Some(pin), Some(axle)) = (parts.get(&pid), parts[&pid].axle) else {
                continue;
            };
            if pin_fits_slider(pin, slider) {
                let MechKind::CrankPin { offset } = pin.kind else {
                    continue;
                };
                fits.push(Edge::CrankSlider {
                    pin: pin.id,
                    axle,
                    slider: slider.id,
                    crank_radius: offset,
                    pitman_len,
                });
            }
        }
        if fits.len() == 1 {
            out.push(fits[0]);
        }
    }
    out
}
