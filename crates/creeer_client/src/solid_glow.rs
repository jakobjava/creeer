//! How a carved piece glows by its heat (`solid_view.rs`; ADR-0169).

use creeer_net::entity::Glow;
use creeer_render::scene::Material;
use creeer_sim::solid::SolidBody;

/// The material glowing at the temperature the solid was told with (a standing tree's, a felled
/// crown's branches'): Planck colour and strength above the Draper point, below it unchanged.
pub(super) fn glowing(material: Material, solid: &SolidBody) -> Material {
    #[allow(clippy::cast_possible_truncation)] // presentation only
    let celsius = (solid.heat.surface_k - 273.15) as f32;
    crate::physics_view::incandescent(material, celsius)
}

/// The material glowing as told: all of it, or an ember creeping over a share of it.
pub(super) fn glowing_so(material: Material, glow: Glow) -> Material {
    let kelvin = f32::from(glow.kelvin);
    let hot = crate::physics_view::incandescent(material, kelvin - 273.15);
    if hot.emission > 0.0 {
        material.smouldering(kelvin, hot.emission, f32::from(glow.share) / 100.0)
    } else {
        material
    }
}
/// `material` as a coal burning at `kelvin`: bright where air gets at it, dull where ash lies.
/// (Glowing alike all over, a heap of them was one white patch.)
pub(crate) fn burning(material: Material, kelvin: u16) -> Material {
    glowing_so(material, Glow { kelvin, share: 99 })
}
