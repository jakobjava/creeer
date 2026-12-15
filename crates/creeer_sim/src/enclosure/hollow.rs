//! The generic hollow-piece link (G3.2 step 7 fix round,
//! research 5.4), split from `wall.rs` for the 400-line limit: a
//! hollow wall (any form — block, rod, lump) as a two-node thermal
//! link between a hot cavity and the charge it holds, built ONLY
//! from measured numbers (areas, thickness, masses). No form is
//! matched and no object kind is named (LAWS 1/7): a caller that
//! measured a rod, a block or a lump wall states the same numbers
//! and gets the same link. Ordinary `creeer_thermal` links only.

use creeer_materials::Material;
use creeer_thermal::environment::grey_exchange;
use creeer_thermal::{Enthalpy, Link, Medium, Network, NodeId, Shape};
use std::sync::Arc;

/// Measured inputs for a hollow-piece link (research 5.4): the
/// outer and inner surface areas (m2), wall thickness (m) and wall
/// mass (kg) measured from the hollow piece however it was made,
/// its material row, the charge mass (kg) and its material row
/// (enthalpy curve only), the cavity contents the outer face
/// radiates against, and the jet state.
#[derive(Clone, Debug)]
pub struct HollowLinkSpec {
    pub outer_area_m2: f64,
    pub inner_area_m2: f64,
    pub wall_thickness_m: f64,
    pub wall_mass_kg: f64,
    pub material: Material,
    pub charge_mass_kg: f64,
    pub charge_material: Material,
    pub cavity_area_m2: f64,
    pub cavity_emissivity: f64,
    pub jet_speed_m_s: f64,
    pub pressure_pa: f64,
    pub gravity: f64,
    pub initial_k: f64,
}

/// A hollow wall as a two-node thermal link: the outer node (the
/// wall mass) receives cavity radiation (lumped F≈1) and jet
/// convection from the surrounding gas; the inner node is the
/// charge, joined to the outer by conduction `k A / L` across the
/// wall — the 2-node split `heat_state::Lump` builds, with the
/// inner node's boundary being the charge instead of ambient.
#[derive(Debug)]
pub struct HollowLink {
    network: Network,
    outer: NodeId,
    inner: NodeId,
    cavity: NodeId,
    gas: NodeId,
}

impl HollowLink {
    /// Builds the link from measured inputs. Conduction area is
    /// the geometric mean of the outer and inner areas (the
    /// hollow-wall mean-area approximation, stated — the same
    /// formula for every form, since forms never reach here).
    pub fn new(spec: &HollowLinkSpec) -> Self {
        assert!(
            spec.outer_area_m2 > 0.0
                && spec.inner_area_m2 > 0.0
                && spec.wall_thickness_m > 0.0
                && spec.wall_mass_kg > 0.0
                && spec.charge_mass_kg > 0.0
                && spec.cavity_area_m2 > 0.0
                && (0.0..=1.0).contains(&spec.cavity_emissivity)
                && spec.jet_speed_m_s >= 0.0
                && spec.pressure_pa > 0.0
                && spec.initial_k > 0.0,
            "a hollow link needs measured areas, a wall, a charge and a cavity"
        );
        let cond_area = (spec.outer_area_m2 * spec.inner_area_m2).sqrt();
        let factor = grey_exchange(
            spec.cavity_area_m2,
            spec.cavity_emissivity,
            spec.outer_area_m2,
            spec.material.emissivity,
            1.0,
        );
        let mut network = Network::new(spec.gravity);
        let outer_h = Arc::new(Enthalpy::new(
            &spec.material.specific_heat,
            spec.material.melting,
        ));
        let outer = network.add_mass(spec.wall_mass_kg, outer_h, spec.initial_k);
        let inner_h = Arc::new(Enthalpy::new(
            &spec.charge_material.specific_heat,
            spec.charge_material.melting,
        ));
        let inner = network.add_mass(spec.charge_mass_kg, inner_h, spec.initial_k);
        let cavity = network.add_fixed(spec.initial_k);
        let gas = network.add_fixed(spec.initial_k);
        network.link(Link::Radiation {
            nodes: (outer, cavity),
            factor,
        });
        // Equivalent sphere from the outer area (pi d^2 = A_outer)
        // for the jet correlation's shape length.
        let d = (spec.outer_area_m2 / std::f64::consts::PI).sqrt();
        network.link(Link::Convection {
            nodes: (outer, gas),
            medium: Medium::air(),
            area: spec.outer_area_m2,
            shape: Shape::Sphere(d.max(1e-6)),
            speed: spec.jet_speed_m_s,
            pressure: spec.pressure_pa,
        });
        network.link(Link::Conduction {
            nodes: (outer, inner),
            conductivity: Arc::new(spec.material.conductivity.clone()),
            area: cond_area,
            length: spec.wall_thickness_m,
        });
        Self {
            network,
            outer,
            inner,
            cavity,
            gas,
        }
    }

    /// Steps the link `dt` seconds with the cavity contents at
    /// `cavity_k` and the surrounding gas (the jet's stream) at
    /// `gas_k`.
    pub fn step(&mut self, dt: f64, cavity_k: f64, gas_k: f64) {
        assert!(
            dt > 0.0 && dt.is_finite(),
            "a hollow link step needs a duration"
        );
        self.network.set_fixed(self.cavity, cavity_k);
        self.network.set_fixed(self.gas, gas_k);
        self.network.step(dt);
    }

    /// Outer wall node temperature (K).
    pub fn outer_k(&self) -> f64 {
        self.network.temperature(self.outer)
    }

    /// Charge (inner) node temperature (K).
    pub fn inner_k(&self) -> f64 {
        self.network.temperature(self.inner)
    }

    /// Stored heat (J, from 20 degC) in wall plus charge.
    pub fn stored_joules(&self) -> f64 {
        self.network.stored()
    }

    /// The link network (its ledger closes every step).
    pub fn network(&self) -> &Network {
        &self.network
    }
}
