//! Island assembly: discovering couplings between axles (coaxial, gear mesh, belt
//! span) by grid neighbours, and building one [`creeer_mech::Drivetrain`] per island.

use super::topology::{
    BEARING_COULOMB, BEARING_VISCOUS, BELT_EFFICIENCY, COAXIAL_GAP_TOL, GEAR_AXIAL_TOL,
    GEAR_BACKLASH, GEAR_MESH_TOL, Island, PARALLEL_DOT, SHAFT_DAMPING, SHAFT_STIFFNESS,
};
use super::types::{BeltLink, ElemKey, ElemState, MechId, MechKind, MechPart, MountHost};
use creeer_math::glam::DVec3;
use creeer_mech::{Drivetrain, Element, HOUSING, belt_capacity};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug)]
pub(super) enum Edge {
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
    pub(super) fn endpoints(self) -> (MechId, MechId) {
        match self {
            Self::Coaxial { a, b, .. } | Self::Gear { a, b, .. } | Self::Belt { a, b, .. } => {
                (a, b)
            }
        }
    }
}

/// Grid cell (m) for neighbour bucketing in [`collect_edges`]: larger than any
/// coupling's reach — coaxial centres at most ½(4+4)+0.1 = 4.1 m apart (axle lengths
/// validate to ≤ 4 m), gear centres at most (1+1)+0.135 m — so 27 neighbouring cells
/// always contain every candidate pair (mech #14).
const CELL: f64 = 4.2;

// World positions sit within a planet radius (~6.4e6 m), so cell indices stay
// under ~2e6 — far inside i32; the cast cannot truncate at any reachable pose.
#[allow(clippy::cast_possible_truncation)]
fn cell_of(p: DVec3) -> (i32, i32, i32) {
    (
        (p.x / CELL).floor() as i32,
        (p.y / CELL).floor() as i32,
        (p.z / CELL).floor() as i32,
    )
}

/// Candidate ids near `pos` from a bucketed grid: ids greater than `after`, sorted.
fn neighbours(
    grid: &BTreeMap<(i32, i32, i32), Vec<MechId>>,
    pos: DVec3,
    after: MechId,
) -> Vec<MechId> {
    let (x, y, z) = cell_of(pos);
    let mut out = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if let Some(ids) = grid.get(&(x + dx, y + dy, z + dz)) {
                    out.extend(ids.iter().copied().filter(|&id| id > after));
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Discovers coaxial couplings, gear meshes and belt spans. Returns the edges and how
/// many candidate pairs were actually compared (neighbour-bucketed, not all pairs).
pub(super) fn collect_edges(
    parts: &BTreeMap<MechId, MechPart>,
    belts: &BTreeMap<u32, BeltLink>,
    axles: &[MechId],
) -> (Vec<Edge>, usize) {
    let mut edges = Vec::new();
    let mut compared = 0usize;
    // 1) Coaxial axle couplings, axle against its grid neighbours only.
    let mut axle_grid: BTreeMap<(i32, i32, i32), Vec<MechId>> = BTreeMap::new();
    for &id in axles {
        axle_grid
            .entry(cell_of(parts[&id].world_pos))
            .or_default()
            .push(id);
    }
    for &a in axles {
        let pa = &parts[&a];
        for b in neighbours(&axle_grid, pa.world_pos, a) {
            compared += 1;
            let pb = &parts[&b];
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
    // 2) Parallel auto-meshing spur gears, gear against its grid neighbours only.
    let gears: Vec<&MechPart> = parts
        .values()
        .filter(|p| matches!(p.kind, MechKind::Gear { .. }))
        .collect();
    let mut gear_grid: BTreeMap<(i32, i32, i32), Vec<MechId>> = BTreeMap::new();
    for g in &gears {
        gear_grid
            .entry(cell_of(g.world_pos))
            .or_default()
            .push(g.id);
    }
    for ga in &gears {
        for bid in neighbours(&gear_grid, ga.world_pos, ga.id) {
            compared += 1;
            let gb = &parts[&bid];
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
    (edges, compared)
}

/// The element keys `build_island` assigns for this component/edge set, in
/// element order. A rebuilt component may reuse its previous island only
/// when this matches the island's own keys (REVIEW-2 #4).
pub(super) fn elem_keys_for(comp: &[MechId], edges: &[Edge]) -> Vec<ElemKey> {
    let comp_set: BTreeSet<MechId> = comp.iter().copied().collect();
    let mut keys = Vec::new();
    for &id in comp {
        keys.push(ElemKey::Bearing(id));
        keys.push(ElemKey::Brake(id));
    }
    let mut seen_pair: BTreeSet<(MechId, MechId)> = BTreeSet::new();
    for e in edges {
        let (a, b) = e.endpoints();
        if !comp_set.contains(&a) || !comp_set.contains(&b) {
            continue;
        }
        let pair = (a.min(b), a.max(b));
        match *e {
            Edge::Coaxial { sign, .. } => {
                if !seen_pair.insert(pair) {
                    continue;
                }
                keys.push(if sign > 0.0 {
                    ElemKey::Shaft(pair.0, pair.1)
                } else {
                    ElemKey::Gear(pair.0, pair.1)
                });
            }
            Edge::Gear { .. } => {
                if seen_pair.insert(pair) {
                    keys.push(ElemKey::Gear(pair.0, pair.1));
                }
            }
            Edge::Belt { belt_id, .. } => keys.push(ElemKey::Belt(belt_id)),
        }
    }
    keys
}

pub(super) fn build_island(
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
    let elem_keys = elem_keys_for(comp, edges);
    let comp_set: BTreeSet<MechId> = comp.iter().copied().collect();
    let host = comp
        .iter()
        .map(|id| parts[id].host)
        .find(|h| matches!(h, MountHost::Entity(..)))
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
        let brake_idx = dt.add(Element::Clutch {
            a: node,
            b: HOUSING,
            capacity: 0.0,
        });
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
                } else {
                    dt.add(Element::Gear {
                        a: na,
                        b: nb,
                        ratio: -1.0,
                        efficiency: 0.99,
                        backlash: 0.0,
                    });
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
                    backlash: GEAR_BACKLASH,
                });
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
                    efficiency: BELT_EFFICIENCY,
                    capacity,
                });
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
