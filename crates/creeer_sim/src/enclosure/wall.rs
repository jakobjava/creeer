//! Kiln walls from solids, and the generic hollow-piece link (G3.2 step 7,
//! research 2.4/2.7/5.4): bounding wall solids enter the enclosure as per-solid
//! thermal node pairs on one ordinary `creeer_thermal::Network` — no new solver,
//! no object-kind branching (LAWS 1/7). Inner/outer half-mass nodes join by
//! `Conduction k(Tmean) A / L` (`A` summed hot-face area, `L` smallest extent);
//! the outer node trades with surroundings by still-air convection + radiation
//! at row emissivity (`MemberHeat` pattern); the inner node receives cavity
//! radiation through `grey_exchange(A_contents, eps_contents, A_face, eps_wall,
//! F)`, `F` the unit's face share — the F≈1 closed-cavity approximation
//! (research 5.4; contents heat ~10-20 % fast vs a view-factor network).
//! This is lump<->wall radiation; step 4 rejected lump<->lump cavity links.
//! Two drivers feed the inner nodes (one path): a fixed cavity node (standalone
//! rigs), or booked joules via `receive` after the caller deducted exactly
//! those from the contents (enclosure path — combined ledger closes).
//! Refractory damage accumulates per unit (`RefractoryState`); damaged
//! fraction books leak area `face_area x damage` at rebuild. SI throughout.

use crate::heat_state::{
    RefractoryObs, RefractorySnapshot, RefractoryState, apply_bond_damage, min_thickness,
    service_loss, surface_area,
};
use crate::solid::SolidBody;
use creeer_materials::Material;
use creeer_thermal::environment::grey_exchange;
use creeer_thermal::{Enthalpy, Link, Medium, Network, NodeId, Shape};
use std::sync::Arc;

/// One bounding wall solid as a rebuild states it: the matter, its
/// material row (conductivity curve, emissivity, refractory block,
/// specific heat) and its already-accumulated damaged fraction
/// (0..1, from the previous runtime state — the registry books the
/// leak port from it; fresh walls state 0).
#[derive(Debug)]
pub struct WallSolid {
    pub solid: SolidBody,
    pub material: Material,
    pub damage: f64,
}

/// Rebuild inputs for a wall island: the surroundings, the cavity
/// contents the inner faces radiate against (total exposed content
/// surface and its emissivity — the enclosure's bed), and, for
/// standalone rigs, the cavity boundary temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallBuild {
    pub ambient_k: f64,
    pub pressure_pa: f64,
    pub gravity: f64,
    pub contents_area_m2: f64,
    pub contents_emissivity: f64,
    pub cavity_k: Option<f64>,
}

/// The conduction area (m2) of a wall solid: the summed area of
/// the coplanar exterior faces on its hot face — exterior faces
/// (shared faces between cells are interior, excluded) grouped by
/// plane (quantised normal + offset), the largest group's total.
/// For a slab wall that is the face the cavity sees, summed over
/// however many cells tile it.
pub fn wall_face_area_m2(solid: &SolidBody) -> f64 {
    #[allow(clippy::cast_possible_truncation)]
    fn q(x: f64) -> i64 {
        (x * 1e6).round() as i64
    }
    let shared = solid.shared_face_pairs();
    let interior = |cell: u16, face: u16| {
        shared.iter().any(|f| {
            (f.cell_a == cell && f.face_a == face) || (f.cell_b == cell && f.face_b == face)
        })
    };
    let mut groups: Vec<((i64, i64, i64, i64), f64)> = Vec::new();
    for (ci, cell) in solid.cells().iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let ci = ci as u16;
        for fi in 0..cell.faces.len() {
            #[allow(clippy::cast_possible_truncation)]
            let fi = fi as u16;
            if !interior(ci, fi) {
                let f = &cell.faces[fi as usize];
                let key = (q(f.normal.x), q(f.normal.y), q(f.normal.z), q(f.offset));
                let area = cell.face_area(fi as usize);
                match groups.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, total)) => *total += area,
                    None => groups.push((key, area)),
                }
            }
        }
    }
    groups.iter().map(|(_, t)| *t).fold(0.0f64, f64::max)
}

#[derive(Debug)]
struct WallUnit {
    inner: NodeId,
    outer: NodeId,
    face_area: f64,
    cavity_factor: f64,
    material: Material,
    state: RefractoryState,
    /// The unit's retained solid copy: refractory damage severs
    /// its internal bonds through the ADR-0059 hook as damage
    /// grows (minor 7a wiring; geometry/mass are not re-read —
    /// node masses were fixed at build).
    solid: SolidBody,
    applied_damage: f64,
}

/// The wall island: one network, two nodes per wall solid, outer
/// faces to the surroundings. Stepped beside the hearth at the
/// caller's rate (rebuilt from stated solids on revision events).
#[derive(Debug)]
pub struct WallIsland {
    network: Network,
    units: Vec<WallUnit>,
    cavity: Option<NodeId>,
}

impl WallIsland {
    /// Builds the island from stated wall solids. Node masses are
    /// the solid's planar halves; initial temperatures are its
    /// heat state's surface (inner) and core (outer) values.
    pub fn new(walls: &[WallSolid], build: &WallBuild) -> Self {
        assert!(
            build.ambient_k > 0.0
                && build.pressure_pa > 0.0
                && build.contents_area_m2 > 0.0
                && (0.0..=1.0).contains(&build.contents_emissivity)
                && !walls.is_empty(),
            "a wall island needs an ambient, contents and at least one wall"
        );
        let total_face: f64 = walls.iter().map(|w| wall_face_area_m2(&w.solid)).sum();
        assert!(total_face > 0.0, "wall solids need a face");
        let mut network = Network::new(build.gravity);
        let ambient = network.add_fixed(build.ambient_k);
        let cavity = build.cavity_k.map(|t| network.add_fixed(t));
        let mut units = Vec::with_capacity(walls.len());
        for wall in walls {
            let solid = &wall.solid;
            let material = &wall.material;
            let mass = solid.mass();
            let thickness = min_thickness(solid);
            assert!(
                mass > 0.0 && thickness > 0.0,
                "a wall solid has mass/thickness"
            );
            let face = wall_face_area_m2(solid);
            let share = face / total_face;
            let cavity_factor = grey_exchange(
                build.contents_area_m2,
                build.contents_emissivity,
                face,
                material.emissivity,
                share,
            );
            let enthalpy = Arc::new(Enthalpy::new(&material.specific_heat, material.melting));
            let inner = network.add_mass(0.5 * mass, enthalpy.clone(), solid.heat.surface_k);
            let outer = network.add_mass(0.5 * mass, enthalpy, solid.heat.core_k);
            network.link(Link::Conduction {
                nodes: (inner, outer),
                conductivity: Arc::new(material.conductivity.clone()),
                area: face,
                length: thickness,
            });
            // Outer face: half the exterior (outer face plus half
            // the edge sides, the inner face belonging to the cavity).
            let outer_area = (0.5 * surface_area(solid)).max(1e-9);
            let d = creeer_math::det::cbrt(6.0 * solid.volume() / std::f64::consts::PI);
            network.link(Link::Convection {
                nodes: (outer, ambient),
                medium: Medium::air(),
                area: outer_area,
                shape: Shape::Sphere(d.max(1e-6)),
                speed: 0.0,
                pressure: build.pressure_pa,
            });
            network.link(Link::Radiation {
                nodes: (outer, ambient),
                factor: material.emissivity * outer_area,
            });
            if let Some(cav) = cavity {
                network.link(Link::Radiation {
                    nodes: (inner, cav),
                    factor: cavity_factor,
                });
            }
            let mean0 = 0.5 * (solid.heat.surface_k + solid.heat.core_k);
            units.push(WallUnit {
                inner,
                outer,
                face_area: face,
                cavity_factor,
                state: RefractoryState::seeded(wall.damage, material.refractory, mean0),
                material: material.clone(),
                solid: solid.clone(),
                applied_damage: 0.0,
            });
        }
        Self {
            network,
            units,
            cavity,
        }
    }

    /// Steps the island `dt` seconds; `cavity_k` re-points the
    /// fixed cavity node when a rig stated one. Returns the net
    /// joules dissipated to the surroundings this step (the outer
    /// loss in the combined ledger).
    pub fn step(&mut self, dt: f64, cavity_k: Option<f64>) -> f64 {
        assert!(dt > 0.0 && dt.is_finite(), "a wall step needs a duration");
        if let (Some(node), Some(t)) = (self.cavity, cavity_k) {
            self.network.set_fixed(node, t);
        }
        let (_, diss0, _, _) = self.network.ledger().totals();
        self.network.step(dt);
        for unit in &mut self.units {
            let (inner, outer) = (
                self.network.temperature(unit.inner),
                self.network.temperature(unit.outer),
            );
            // The retained solid's heat follows its nodes (fix round
            // 1, minor 3): its spec is the snapshot's persisted form,
            // so stale build-time heat would break restore equality.
            unit.solid.heat.surface_k = inner;
            unit.solid.heat.core_k = outer;
            let loss = service_loss(&unit.material, inner.max(outer));
            unit.state.update(RefractoryObs {
                row: unit.material.refractory,
                surface_k: inner,
                core_k: outer,
                mean_k: 0.5 * (inner + outer),
                service_loss: loss,
            });
            // Bond hook (minor 7a): only on a damage increase, so
            // steady stepping is never O(bonds) unconditionally.
            let dmg = unit.state.damage();
            if dmg > unit.applied_damage {
                apply_bond_damage(&mut unit.solid, dmg);
                unit.applied_damage = dmg;
            }
        }
        let (_, diss1, _, _) = self.network.ledger().totals();
        diss1 - diss0
    }

    /// Unit `i`'s retained solid, with the bond damage stepping
    /// has severed into it (minor 7a).
    pub fn unit_solid(&self, i: usize) -> &SolidBody {
        &self.units[i].solid
    }

    /// Credits booked cavity joules to one unit's inner node (the
    /// caller deducted exactly these from the contents first).
    pub fn receive(&mut self, unit: usize, joules: f64) {
        let node = self.units[unit].inner;
        self.network.receive(node, joules);
    }

    /// Number of wall solids (node pairs) in the island.
    pub fn unit_count(&self) -> usize {
        self.units.len()
    }

    /// Mass nodes in the island (two per wall solid; the research
    /// 5.4 budget is ~60 nodes per hearth).
    pub fn mass_node_count(&self) -> usize {
        2 * self.units.len()
    }

    /// Hot-face (inner) node temperature of unit `i` (K).
    pub fn inner_k(&self, i: usize) -> f64 {
        self.network.temperature(self.units[i].inner)
    }

    /// Cold-face (outer) node temperature of unit `i` (K).
    pub fn outer_k(&self, i: usize) -> f64 {
        self.network.temperature(self.units[i].outer)
    }

    /// Hottest wall node temperature (K).
    pub fn hottest_k(&self) -> f64 {
        self.units
            .iter()
            .map(|u| {
                self.network
                    .temperature(u.inner)
                    .max(self.network.temperature(u.outer))
            })
            .fold(0.0f64, f64::max)
    }

    /// Damaged fraction of unit `i` (0..1).
    pub fn damage(&self, i: usize) -> f64 {
        self.units[i].state.damage()
    }

    /// Gradient-shock damage component of unit `i`.
    pub fn damage_gradient(&self, i: usize) -> f64 {
        self.units[i].state.gradient_damage()
    }

    /// Completed inversion cycles of unit `i`.
    pub fn inversion_cycles(&self, i: usize) -> u32 {
        self.units[i].state.cycles()
    }

    /// Conduction face area (m2) of unit `i`.
    pub fn face_area(&self, i: usize) -> f64 {
        self.units[i].face_area
    }

    /// Lumped-cavity radiation exchange factor (m2) of unit `i`:
    /// with `sigma * factor * (T_contents^4 - T_inner^4)` the joules
    /// per second the contents radiate to this unit.
    pub fn cavity_factor(&self, i: usize) -> f64 {
        self.units[i].cavity_factor
    }

    /// Total leak area (m2) the damage books: sum over units of
    /// `face_area x damage` — monotone in damage, bounded by the
    /// total wall face.
    pub fn leak_area_m2(&self) -> f64 {
        self.units
            .iter()
            .map(|u| u.face_area * u.state.damage())
            .sum()
    }

    /// Stored heat (J, from 20 degC) in the island's wall nodes.
    pub fn stored_joules(&self) -> f64 {
        self.network.stored()
    }

    /// The island network (its ledger closes every step).
    pub fn network(&self) -> &Network {
        &self.network
    }

    /// Every unit's exact continuation state (fire step 9): the
    /// retained solid as its spec (bond severs stepping applied,
    /// included), both node temperatures, the refractory books and
    /// the damage already applied to the retained solid. Rebuilding
    /// from these (solids' heat set to the node temperatures, then
    /// [`restore_units`](Self::restore_units)) resumes bit for bit:
    /// node masses and links re-derive from the same solids/rows.
    pub fn snapshot(&self) -> Vec<WallUnitState> {
        self.units
            .iter()
            .map(|u| WallUnitState {
                // The persisted spec carries the node temperatures
                // (synced in `step`; repeated here so a snapshot taken
                // after a bare `receive` still reads current nodes).
                spec: {
                    let mut solid = u.solid.clone();
                    solid.heat.surface_k = self.network.temperature(u.inner);
                    solid.heat.core_k = self.network.temperature(u.outer);
                    solid.spec()
                },
                inner_k: self.network.temperature(u.inner),
                outer_k: self.network.temperature(u.outer),
                refractory: u.state.snapshot(),
                applied_damage: u.applied_damage,
            })
            .collect()
    }

    /// Restores refractory books and applied damage from a snapshot
    /// taken of this island's twin (unit order and count must match;
    /// node temperatures arrive exact through the rebuilt solids).
    pub fn restore_units(&mut self, states: &[WallUnitState]) {
        assert_eq!(
            states.len(),
            self.units.len(),
            "a wall snapshot fits its island"
        );
        for (unit, s) in self.units.iter_mut().zip(states) {
            unit.state.restore(s.refractory);
            unit.applied_damage = s.applied_damage;
        }
    }
}

/// One wall unit's exact continuation state (see
/// [`WallIsland::snapshot`]). Temperatures are the node pair's
/// (K, inner hot face first); the spec is the retained solid's.
#[derive(Clone, Debug, PartialEq)]
pub struct WallUnitState {
    pub spec: crate::solid::codec::SolidSpec,
    pub inner_k: f64,
    pub outer_k: f64,
    pub refractory: RefractorySnapshot,
    pub applied_damage: f64,
}
