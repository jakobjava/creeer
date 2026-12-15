//! The hollow-piece crucible link (G3.2 step 7, research 5.4),
//! split from `wall.rs` for the 400-line limit: a hollow piece's
//! wall as a two-node thermal link between a hot cavity and the
//! charge it holds. Ordinary `creeer_thermal` links only.

use crate::items::{Form, Piece};
use creeer_materials::Material;
use creeer_math::glam::DVec3;
use creeer_thermal::environment::grey_exchange;
use creeer_thermal::{Enthalpy, Link, Medium, Network, NodeId, Shape};
use std::sync::Arc;

/// Stated inputs for a crucible link (research 5.4): a hollow piece
/// (its `wall` thickness and block form are the geometry), its
/// material row, the charge mass and its material row (enthalpy
/// curve only — melting is the metal track's), the cavity contents
/// the outer face radiates against, and the tuyere jet state.
#[derive(Clone, Debug)]
pub struct CrucibleSpec {
    pub piece: Piece,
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

/// A hollow piece as a two-node thermal link: the outer node (the
/// piece's wall mass) receives cavity radiation (lumped F≈1) and
/// jet convection from the surrounding gas; the inner node is the
/// charge, joined to the outer by conduction `k A / L` across the
/// piece wall — the 2-node split `heat_state::Lump` builds, with
/// the inner node's boundary being the charge instead of ambient.
/// No crucible kind: any hollow piece links this way.
#[derive(Debug)]
pub struct Crucible {
    network: Network,
    outer: NodeId,
    inner: NodeId,
    cavity: NodeId,
    gas: NodeId,
}

fn box_surface(size: DVec3) -> f64 {
    2.0 * (size.x * size.y + size.y * size.z + size.z * size.x)
}

impl Crucible {
    /// Builds the link from a hollow block piece. Conduction area
    /// is the geometric mean of the outer and inner block surfaces
    /// (the hollow-box mean-area approximation, stated).
    pub fn new(spec: &CrucibleSpec) -> Self {
        let Form::Block { size } = spec.piece.form else {
            panic!("a hollow-piece link needs a block form (Piece::inside)");
        };
        assert!(
            spec.piece.inside().is_some()
                && spec.charge_mass_kg > 0.0
                && spec.cavity_area_m2 > 0.0
                && (0.0..=1.0).contains(&spec.cavity_emissivity)
                && spec.jet_speed_m_s >= 0.0
                && spec.pressure_pa > 0.0
                && spec.initial_k > 0.0,
            "a crucible link needs a hollow piece, a charge and a cavity"
        );
        let wall = spec.piece.wall;
        let inner_size = size - DVec3::splat(2.0 * wall);
        let outer_area = box_surface(size);
        let inner_area = box_surface(inner_size);
        let cond_area = (outer_area * inner_area).sqrt();
        let factor = grey_exchange(
            spec.cavity_area_m2,
            spec.cavity_emissivity,
            outer_area,
            spec.material.emissivity,
            1.0,
        );
        let mut network = Network::new(spec.gravity);
        let outer_h = Arc::new(Enthalpy::new(
            &spec.material.specific_heat,
            spec.material.melting,
        ));
        let outer = network.add_mass(spec.piece.mass(), outer_h, spec.initial_k);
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
        let d = creeer_math::det::cbrt(6.0 * spec.piece.form.volume() / std::f64::consts::PI);
        network.link(Link::Convection {
            nodes: (outer, gas),
            medium: Medium::air(),
            area: outer_area,
            shape: Shape::Sphere(d.max(1e-6)),
            speed: spec.jet_speed_m_s,
            pressure: spec.pressure_pa,
        });
        network.link(Link::Conduction {
            nodes: (outer, inner),
            conductivity: Arc::new(spec.material.conductivity.clone()),
            area: cond_area,
            length: wall,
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
            "a crucible step needs a duration"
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
