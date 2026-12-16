//! The synthesised law of a cast alloy composition, split out of `alloy.rs` to keep
//! that file under its line cap (an `impl` block of the same table, not a new type).

use super::AlloyTable;
use crate::law::MatterLaw;

impl AlloyTable {
    /// The synthesised law of a cast composition: `density_kg_m3` is the
    /// born solid's measured (porous) density, `cooling_k_s` the rate
    /// recorded through the freezing range at freezing (<= 0: unknown, no
    /// grain bump). Isotropic metal convention as the engineering rows
    /// (von Mises shear, gross process energies at 6 x tau).
    pub fn law(
        &self,
        composition: &[(String, f64)],
        density_kg_m3: f64,
        cooling_k_s: f64,
    ) -> Option<MatterLaw> {
        let (family, pct) = self.family(composition)?;
        let sound = family.density.at(pct);
        let porosity = if density_kg_m3 > 0.0 {
            (1.0 - density_kg_m3 / sound).clamp(0.0, 0.95)
        } else {
            0.0
        };
        let por = self.porosity_curves();
        let e_factor = por.youngs_factor.at(porosity);
        let young = family.youngs.at(pct) * e_factor;
        let shear = family.shear.at(pct) * e_factor;
        let bump = if cooling_k_s > 0.0 {
            family
                .hall_petch
                .at(family.grain.at(family.das.at(cooling_k_s)))
        } else {
            0.0
        };
        let yield_strength = family.yield_strength.at(pct) * por.yield_factor.at(porosity) + bump;
        // Ultimate keeps the ordering ultimate >= yield after the bump.
        let ultimate =
            (family.ultimate.at(pct) * por.ultimate_factor.at(porosity)).max(yield_strength);
        let tau = 0.577 * yield_strength;
        let fracture = family.fracture.at(pct) * por.fracture_factor.at(porosity);
        let grain_size = (cooling_k_s > 0.0).then(|| family.grain.at(family.das.at(cooling_k_s)));
        Some(MatterLaw {
            density: if density_kg_m3 > 0.0 {
                density_kg_m3
            } else {
                sound
            },
            e_par: Some(young),
            e_perp: Some(young),
            g_par: Some(shear),
            f_t_par: ultimate,
            f_t_perp: ultimate,
            f_c_par: ultimate,
            f_c_perp: ultimate,
            f_m_par: ultimate,
            f_v: tau,
            hankinson_n: [2.0; 4],
            g_split: fracture,
            g_cross: fracture,
            g_shear: fracture,
            r_par: fracture,
            r_perp: fracture,
            tau_par: tau,
            tau_perp: tau,
            hardness: family.hardness.at(pct) * por.hardness_factor.at(porosity),
            u_saw: 6.0 * tau,
            u_bore: 6.0 * tau,
            saw_rip_factor: 1.0,
            restitution: family.restitution,
            bite_across: family.bite_across,
            bite_with_grain: family.bite_with_grain,
            flake_thick_share: family.flake_thick_share,
            flake_aspect: family.flake_aspect,
            flake_plane_tilt: family.flake_plane_tilt,
            flake_extent_cap: family.flake_extent_cap,
            flake_patch_factor: family.flake_patch_factor,
            yield_strength,
            ultimate,
            elongation: (family.elongation.at(pct) * por.elongation_factor.at(porosity)).max(0.0),
            grain_size,
            bark_thickness: None,
            bark_separation: None,
        })
    }
}
