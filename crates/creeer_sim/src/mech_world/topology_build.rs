//! Island assembly: the coupling edges between axles (discovered in
//! `topology_edges`) and building one [`creeer_mech::Drivetrain`] per island.

use super::topology::{
    BEARING_COULOMB, BEARING_VISCOUS, BELT_EFFICIENCY, CrankDrive, GEAR_BACKLASH, Island,
    SHAFT_DAMPING, SHAFT_STIFFNESS,
};
use super::types::{ElemKey, ElemState, MechId, MechKind, MechPart, MountHost};
use creeer_math::glam::DVec3;
use creeer_mech::{Drivetrain, Element, HOUSING};
use std::collections::{BTreeMap, BTreeSet};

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
    /// Crank-slider pitman: crank pin part `pin` on shaft `axle` driving the
    /// prismatic `slider` part. Geometry (pin offset r, pitman datum L) is
    /// the mounting datum, checked against placed poses at discovery.
    CrankSlider {
        pin: MechId,
        axle: MechId,
        slider: MechId,
        crank_radius: f64,
        pitman_len: f64,
    },
}

impl Edge {
    pub(super) fn endpoints(self) -> (MechId, MechId) {
        match self {
            Self::Coaxial { a, b, .. } | Self::Gear { a, b, .. } | Self::Belt { a, b, .. } => {
                (a, b)
            }
            Self::CrankSlider { axle, slider, .. } => (axle, slider),
        }
    }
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
            Edge::CrankSlider { axle, slider, .. } => {
                if !seen_pair.insert((axle.min(slider), axle.max(slider))) {
                    continue;
                }
                keys.push(ElemKey::CrankSlider(axle, slider));
            }
        }
    }
    keys
}

/// The gear ratios `build_island` bakes for this component/edge set, by axle
/// pair. `ElemKey::Gear` is pair-only, so a same-radius gear replaced with
/// different teeth would reuse the stale ratio without this part of the
/// stamp (round-1 item 6). First edge per pair wins, as in `build_island`.
pub(super) fn gear_ratios_for(
    comp: &[MechId],
    edges: &[Edge],
) -> BTreeMap<(MechId, MechId), f64> {
    let comp_set: BTreeSet<MechId> = comp.iter().copied().collect();
    let mut seen_pair: BTreeSet<(MechId, MechId)> = BTreeSet::new();
    let mut ratios = BTreeMap::new();
    for e in edges {
        let (a, b) = e.endpoints();
        if !comp_set.contains(&a) || !comp_set.contains(&b) {
            continue;
        }
        let pair = (a.min(b), a.max(b));
        match *e {
            Edge::Coaxial { sign, .. } => {
                if seen_pair.insert(pair) && sign <= 0.0 {
                    ratios.insert(pair, -1.0);
                }
            }
            Edge::Gear { ratio, .. } => {
                if seen_pair.insert(pair) {
                    ratios.insert(pair, ratio);
                }
            }
            Edge::Belt { .. } => {}
            Edge::CrankSlider { axle, slider, .. } => {
                seen_pair.insert((axle.min(slider), axle.max(slider)));
            }
        }
    }
    ratios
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
    let mut slider_node = BTreeMap::new();
    let mut drives: BTreeMap<MechId, CrankDrive> = BTreeMap::new();
    let mut node_brake = BTreeMap::new();
    let mut belt_elem = BTreeMap::new();
    let elem_keys = elem_keys_for(comp, edges);
    let comp_set: BTreeSet<MechId> = comp.iter().copied().collect();
    let host = comp
        .iter()
        .map(|id| parts[id].host)
        .find(|h| matches!(h, MountHost::Entity(..)))
        .unwrap_or(MountHost::World);
    // Crank drives in this component, by slider: the slider node's place
    // derives from its crank's saved angle (translation is derived state).
    for e in edges {
        if let Edge::CrankSlider {
            pin,
            axle,
            slider,
            crank_radius,
            pitman_len,
        } = *e
            && comp_set.contains(&axle)
            && comp_set.contains(&slider)
        {
            drives.insert(
                slider,
                CrankDrive {
                    pin,
                    axle,
                    crank_radius,
                    pitman_len,
                },
            );
        }
    }
    for &id in comp {
        let p = &parts[&id];
        let node = if let MechKind::Slider { mass, pitman_len } = p.kind {
            let node = dt.slider(mass.max(0.01), p.world_axis);
            // Driven: place on x(θ) of the crank's saved angle, speed as
            // saved (a fresh mount onto a turning shaft is an engagement
            // impact the solver's latch books, not a silent snap). Free:
            // place is the datum plus the saved translation.
            let coord = match drives.get(&id) {
                Some(drive) => creeer_mech::crank_slider_x(
                    parts[&drive.axle].angle,
                    drive.crank_radius,
                    drive.pitman_len,
                ),
                None => pitman_len + p.angle,
            };
            dt.set_coord(node, coord);
            slider_node.insert(id, node);
            node
        } else {
            let j = inertia.get(&id).copied().unwrap_or(0.05).max(0.01);
            let node = dt.part(j, p.world_axis);
            // The part's saved angle is its place: a crank-slider's Jacobian
            // and slider place derive from it on the first step, wrapped to
            // [0, 2π) exactly as write-back leaves it (bit-exact restore).
            dt.set_coord(node, p.angle);
            axle_node.insert(id, node);
            node
        };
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
        node_brake.insert(id, brake_idx);
    }
    let mut seen_pair: BTreeSet<(MechId, MechId)> = BTreeSet::new();
    for e in edges {
        let (a, b) = e.endpoints();
        if !comp_set.contains(&a) || !comp_set.contains(&b) {
            continue;
        }
        if let Edge::CrankSlider {
            pin: _,
            axle,
            slider,
            crank_radius,
            pitman_len,
        } = *e
        {
            if !seen_pair.insert((axle.min(slider), axle.max(slider))) {
                continue;
            }
            dt.add(Element::CrankSlider {
                a: axle_node[&axle],
                b: slider_node[&slider],
                crank_radius,
                pitman_len,
            });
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
            Edge::CrankSlider { .. } => unreachable!("handled above"),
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
    let inertia: BTreeMap<MechId, f64> = comp
        .iter()
        .map(|&id| (id, inertia.get(&id).copied().unwrap_or(0.0)))
        .collect();
    Island {
        drivetrain: dt,
        axle_node,
        slider_node,
        drives,
        node_brake,
        belt_elem,
        host,
        elem_keys,
        stamp,
        inertia,
        gear_ratios: gear_ratios_for(comp, edges),
    }
}
