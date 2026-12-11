//! P4 drivetrain island discovery and [`creeer_mech::Drivetrain`] assembly (G3.1, ADR-0045).
//! Rebuilt when mechanical topology changes (`dirty == true`) or when a member host has
//! moved relative to its island-mates since the rebuild (poses are stamped per island),
//! preserving shaft angular speeds and handling jammed cyclic gear meshes safely without
//! singular constraints.

use super::types::{BeltLink, ElemKey, ElemState, MechId, MechKind, MechPart, MountHost};
use creeer_math::glam::DVec3;
use creeer_mech::{Drivetrain, Element, HOUSING, Node, belt_capacity};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

/// Max centre-to-centre tolerance for two spur gears to auto-mesh (m).
const GEAR_MESH_TOL: f64 = 0.035;
/// Max axial offset between two meshing spur gears (m).
const GEAR_AXIAL_TOL: f64 = 0.10;
/// Max end-to-end distance for two coaxial axles to couple automatically (m).
const COAXIAL_GAP_TOL: f64 = 0.10;
/// Minimum |dot| between two shaft axes to count as parallel/coaxial (~10°).
const PARALLEL_DOT: f64 = 0.985;
/// Default bearing viscous damping (N·m·s/rad) and dry Coulomb friction (N·m).
const BEARING_VISCOUS: f64 = 0.03;
const BEARING_COULOMB: f64 = 0.12;
/// Holding torque of an engaged ratchet/feathering brake or jammed cyclic mesh (N·m).
pub(super) const BRAKE_CAPACITY: f64 = 4_000.0;
/// Compliant shaft coupling torsional stiffness (N·m/rad) and damping (N·m·s/rad).
const SHAFT_STIFFNESS: f64 = 6_000.0;
const SHAFT_DAMPING: f64 = 60.0;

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

#[derive(Clone, Copy, Debug)]
enum Edge {
    Coaxial {
        a: MechId,
        b: MechId,
        sign: f64,
    },
    Gear {
        a: MechId,
        b: MechId,
        ratio: f64,
    },
    Belt {
        belt_id: u32,
        a: MechId,
        b: MechId,
        ratio: f64,
        capacity: f64,
    },
}

impl Edge {
    fn endpoints(self) -> (MechId, MechId) {
        match self {
            Self::Coaxial { a, b, .. } | Self::Gear { a, b, .. } | Self::Belt { a, b, .. } => {
                (a, b)
            }
        }
    }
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
    let edges = collect_edges(parts, belts, &axles);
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

fn collect_edges(
    parts: &BTreeMap<MechId, MechPart>,
    belts: &BTreeMap<u32, BeltLink>,
    axles: &[MechId],
) -> Vec<Edge> {
    let mut edges = Vec::new();
    // 1) Coaxial axle couplings.
    for i in 0..axles.len() {
        for j in (i + 1)..axles.len() {
            let (pa, pb) = (&parts[&axles[i]], &parts[&axles[j]]);
            let (MechKind::Axle { length: la, .. }, MechKind::Axle { length: lb, .. }) =
                (pa.kind, pb.kind)
            else {
                continue;
            };
            if !(la > 0.0 && lb > 0.0) {
                continue;
            }
            let dot = pa.world_axis.dot(pb.world_axis);
            if dot.abs() < PARALLEL_DOT {
                continue;
            }
            let diff = pb.world_pos - pa.world_pos;
            let along = diff.dot(pa.world_axis);
            let radial = (diff - pa.world_axis * along).length();
            let gap = along.abs() - 0.5 * (la + lb);
            if radial < 0.04 && gap.abs() <= COAXIAL_GAP_TOL {
                edges.push(Edge::Coaxial {
                    a: pa.id,
                    b: pb.id,
                    sign: dot.signum(),
                });
            }
        }
    }
    // 2) Parallel auto-meshing spur gears.
    let gears: Vec<&MechPart> = parts
        .values()
        .filter(|p| matches!(p.kind, MechKind::Gear { .. }))
        .collect();
    for i in 0..gears.len() {
        for j in (i + 1)..gears.len() {
            let (ga, gb) = (gears[i], gears[j]);
            let (Some(aa), Some(ab)) = (ga.axle, gb.axle) else {
                continue;
            };
            if aa == ab {
                continue;
            }
            let (
                MechKind::Gear {
                    radius: ra,
                    teeth: ta,
                },
                MechKind::Gear {
                    radius: rb,
                    teeth: tb,
                },
            ) = (ga.kind, gb.kind)
            else {
                continue;
            };
            // A zero-tooth or negative-radius gear has no mesh ratio (mech #2).
            if ta == 0 || tb == 0 || !(ra > 0.0 && rb > 0.0) {
                continue;
            }
            let dot = ga.world_axis.dot(gb.world_axis);
            if dot.abs() < PARALLEL_DOT {
                continue;
            }
            let diff = gb.world_pos - ga.world_pos;
            let axial = diff.dot(ga.world_axis).abs();
            let radial = (diff - ga.world_axis * diff.dot(ga.world_axis)).length();
            if axial <= GEAR_AXIAL_TOL && (radial - (ra + rb)).abs() <= GEAR_MESH_TOL {
                let ratio = -dot.signum() * f64::from(ta) / f64::from(tb);
                edges.push(Edge::Gear {
                    a: aa,
                    b: ab,
                    ratio,
                });
            }
        }
    }
    // 3) Explicit belt links between pulleys.
    for belt in belts.values() {
        let (Some(pa), Some(pb)) = (parts.get(&belt.a), parts.get(&belt.b)) else {
            continue;
        };
        let (Some(aa), Some(ab), MechKind::Pulley { radius: ra }, MechKind::Pulley { radius: rb }) =
            (pa.axle, pb.axle, pa.kind, pb.kind)
        else {
            continue;
        };
        if aa == ab
            || !(ra > 0.0 && rb > 0.0)
            || !belt.pretension.is_finite()
            || !belt.mu.is_finite()
        {
            continue;
        }
        // No belt loop exists between non-parallel pulleys (hosts may have turned since
        // the link was made); skip it rather than invent a ratio about crossed axes.
        if pa.world_axis.dot(pb.world_axis).abs() < PARALLEL_DOT {
            continue;
        }
        // The belt is a loop of fixed length: if the hosts have moved so its span no
        // longer fits (carried apart, or shoved together slack), it drives nothing
        // until the span fits again (mech #3).
        let needed = super::types::belt_loop_length((pb.world_pos - pa.world_pos).length(), ra, rb);
        if !belt.length.is_finite() || (needed - belt.length).abs() > 0.05 {
            continue;
        }
        let sign = if pa.world_axis.dot(pb.world_axis) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        // The capstan torque limit acts on node `a` (the first-clicked pulley), so it is
        // ΔT·r_a: ΔT itself is radius-independent given the pretension (mech #6).
        let cap = belt_capacity(belt.pretension, ra, PI, belt.mu);
        edges.push(Edge::Belt {
            belt_id: belt.id,
            a: aa,
            b: ab,
            ratio: sign * (ra / rb.max(1e-4)),
            capacity: cap,
        });
    }
    edges
}

fn build_island(
    parts: &BTreeMap<MechId, MechPart>,
    comp: &[MechId],
    inertia: &BTreeMap<MechId, f64>,
    edges: &[Edge],
    state: &BTreeMap<ElemKey, ElemState>,
) -> Island {
    let mut dt = Drivetrain::new();
    let mut axle_node = BTreeMap::new();
    let mut axle_brake = BTreeMap::new();
    let mut belt_elem = BTreeMap::new();
    let mut elem_keys: Vec<ElemKey> = Vec::new();
    let comp_set: BTreeSet<MechId> = comp.iter().copied().collect();
    let host = comp
        .iter()
        .map(|id| parts[id].host)
        .find(|h| matches!(h, MountHost::Entity(_)))
        .unwrap_or(MountHost::World);
    for &id in comp {
        let p = &parts[&id];
        let j = inertia.get(&id).copied().unwrap_or(0.05).max(0.01);
        let node = dt.part(j, p.world_axis);
        dt.set_speed(node, p.speed);
        dt.add(Element::Bearing {
            a: node,
            viscous: BEARING_VISCOUS,
            coulomb: BEARING_COULOMB,
        });
        elem_keys.push(ElemKey::Bearing(id));
        let brake_idx = dt.add(Element::Clutch {
            a: node,
            b: HOUSING,
            capacity: 0.0,
        });
        elem_keys.push(ElemKey::Brake(id));
        axle_node.insert(id, node);
        axle_brake.insert(id, brake_idx);
    }
    let mut seen_pair: BTreeSet<(MechId, MechId)> = BTreeSet::new();
    for e in edges {
        let (a, b) = e.endpoints();
        if !comp_set.contains(&a) || !comp_set.contains(&b) {
            continue;
        }
        let (na, nb) = (axle_node[&a], axle_node[&b]);
        let key = (a.min(b), a.max(b));
        match *e {
            Edge::Coaxial { sign, .. } => {
                if !seen_pair.insert(key) {
                    continue;
                }
                if sign > 0.0 {
                    dt.add(Element::Shaft {
                        a: na,
                        b: nb,
                        stiffness: SHAFT_STIFFNESS,
                        damping: SHAFT_DAMPING,
                    });
                    elem_keys.push(ElemKey::Shaft(key.0, key.1));
                } else {
                    dt.add(Element::Gear {
                        a: na,
                        b: nb,
                        ratio: -1.0,
                        efficiency: 0.99,
                        backlash: 0.0,
                    });
                    elem_keys.push(ElemKey::Gear(key.0, key.1));
                }
            }
            Edge::Gear { ratio, .. } => {
                if !seen_pair.insert(key) {
                    continue;
                }
                // Always a real gear, even closing a loop: the solver drops dependent
                // constraint rows, so a consistent loop rotates and an inconsistent
                // one jams at ω=0 — no fake brake for either to hide behind (mech #8).
                dt.add(Element::Gear {
                    a: na,
                    b: nb,
                    ratio,
                    efficiency: 0.96,
                    backlash: 0.01,
                });
                elem_keys.push(ElemKey::Gear(key.0, key.1));
            }
            Edge::Belt {
                belt_id,
                ratio,
                capacity,
                ..
            } => {
                let elem = dt.add(Element::Belt {
                    a: na,
                    b: nb,
                    ratio,
                    efficiency: 0.94,
                    capacity,
                });
                elem_keys.push(ElemKey::Belt(belt_id));
                belt_elem.insert(belt_id, elem);
            }
        }
    }
    // Carry each kept element's twist/grip/carried/flow into its rebuilt element.
    for (i, key) in elem_keys.iter().enumerate() {
        if let Some(s) = state.get(key) {
            dt.set_twist(i, s.twist);
            dt.set_grip(i, s.grip);
            dt.set_flow(i, s.flow);
            dt.set_carried(i, s.carried);
        }
    }
    let stamp: BTreeMap<MechId, (DVec3, DVec3)> = comp
        .iter()
        .map(|&id| {
            let p = &parts[&id];
            (id, (p.world_pos, p.world_axis))
        })
        .collect();
    Island {
        drivetrain: dt,
        axle_node,
        axle_brake,
        belt_elem,
        host,
        elem_keys,
        stamp,
    }
}
