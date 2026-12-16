//! Friction heat booked onto a solid's surface node (G3.2 step 2, research `AGENT_REPORT.md`
//! design item 2). The physics books the work each sliding contact dissipates; this module
//! splits that heat between the two bodies and adds each share to its surface shell.
//!
//! The split follows the contact temperature of two semi-infinite bodies at a plane
//! interface (Carslaw and Jaeger, "Conduction of Heat in Solids", section 2.4 on the
//! contact of two bodies): a heat flux divides between them in proportion to their thermal
//! effusivities e = sqrt(k * rho * c), so the body that accepts heat more readily takes
//! more of it. The material values are read at the body's surface temperature.

use super::{SHELL_FRACTION, SolidHeat, TWO_NODE_OVER_M, min_thickness};
use crate::solid::SolidBody;
use creeer_materials::Material;
use creeer_thermal::Enthalpy;

/// Thermal effusivity (J m^-2 s^-1/2 K^-1) of `material` at `t` (K): sqrt(k * rho * c).
pub fn effusivity(material: &Material, t: f64) -> f64 {
    (material.conductivity.at(t) * material.density * material.specific_heat.at(t)).sqrt()
}

/// The share (0 to 1) of a contact's heat that goes into the body of effusivity `e_self`
/// when its partner has `e_other` (Carslaw and Jaeger's split, see the module note).
pub fn contact_share(e_self: f64, e_other: f64) -> f64 {
    e_self / (e_self + e_other)
}

/// Adds `joules` (J) to the surface shell of `solid` (of `material`), raising its surface
/// temperature by the shell's enthalpy. A solid thin enough for one node holds the joules in
/// its whole mass, with the one temperature. Non-positive joules change nothing.
pub fn book_surface_joules(solid: &mut SolidBody, material: &Material, joules: f64) {
    if joules <= 0.0 {
        return;
    }
    let mass = solid.mass();
    let two = min_thickness(solid) > TWO_NODE_OVER_M;
    let enthalpy = Enthalpy::new(&material.specific_heat, material.melting);
    let heat: &mut SolidHeat = &mut solid.heat;
    if two {
        let shell = SHELL_FRACTION * mass;
        let h = enthalpy.at(heat.surface_k) + joules / shell;
        heat.surface_k = enthalpy.temperature(h, heat.surface_k);
    } else {
        let total = super::enthalpy_joules(material, mass, heat) + joules;
        let t = enthalpy.temperature(total / mass, heat.surface_k);
        heat.surface_k = t;
        heat.core_k = t;
    }
}
