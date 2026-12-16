//! How a terrain rock with no engineering row gets its law from its measured
//! compressive strength (`data/rocklaw.ron`): pack ratios with sources, read by
//! the sim's rock-law synthesis. Absent file: no synthesised law (refused).

use serde::Deserialize;

/// The pack's stated ratios a synthesised rock law is built from. Every ratio
/// is pack data (LAWS law 2): a pack that states different ones synthesises
/// different laws with no code change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RockLaw {
    /// Tensile strength = UCS / this.
    pub tensile_divisor: f64,
    /// Bending strength = UCS / this.
    pub bending_divisor: f64,
    /// Shear strength = UCS / this.
    pub shear_divisor: f64,
    /// Boring specific energy = UCS x this (J/m³ per Pa).
    pub bore_factor: f64,
    /// Hankinson exponents `[tension, compression, bending, shear]`: the
    /// strength at grain angle θ is `P·Q / (P·sinⁿθ + Q·cosⁿθ)` for the
    /// mode's parallel strength P and perpendicular strength Q.
    pub hankinson_n: [f64; 4],
    /// Fracture energy opening a crack across the grain = fracture energy x this.
    pub g_cross_ratio: f64,
    /// Fracture energy in shear along the grain = fracture energy x this.
    pub g_shear_ratio: f64,
    /// Atkins separation work cutting along and across the grain (`r_par` and
    /// `r_perp`) = fracture energy x this.
    pub separation_ratio: f64,
    /// Ripping along the grain costs this share of the cross-grain sawing energy.
    pub saw_rip_factor: f64,
    /// Low-speed restitution of rock on ground (0..1).
    pub restitution: f64,
    /// Soil's rebound against fixed ground (0..1).
    pub ground_restitution: f64,
    /// Bite and brittle-chip fields, the same as an engineering law's (see
    /// `MatterLaw`): a synthesised rock states them in `rocklaw.ron`.
    pub bite_across: f64,
    pub bite_with_grain: f64,
    pub flake_thick_share: f64,
    pub flake_aspect: f64,
    pub flake_plane_tilt: f64,
    pub flake_extent_cap: f64,
    pub flake_patch_factor: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RockLawDef {
    tensile_divisor: f64,
    bending_divisor: f64,
    shear_divisor: f64,
    bore_factor: f64,
    hankinson_n: (f64, f64, f64, f64),
    g_cross_ratio: f64,
    g_shear_ratio: f64,
    separation_ratio: f64,
    saw_rip_factor: f64,
    restitution: f64,
    ground_restitution: f64,
    bite_across: f64,
    bite_with_grain: f64,
    flake_thick_share: f64,
    flake_aspect: f64,
    flake_plane_tilt: f64,
    flake_extent_cap: f64,
    flake_patch_factor: f64,
    #[serde(rename = "sources")]
    _sources: String,
}

impl RockLaw {
    /// The merged rock-law ratios of every pack (`rocklaw.ron`, later packs win),
    /// or `None` where no pack states one.
    ///
    /// # Errors
    /// If a file does not parse or a ratio is outside its sane range. The
    /// ranges mirror the engineering law's own (`MatterLaw::check`): Hankinson
    /// exponents in [1, 3], fracture/separation ratios positive and at most
    /// 100 (shipped wood laws state cross/split energy ratios up to ~36, so
    /// 100 admits any plausible anisotropic claim and refuses a unit slip),
    /// saw rip factor in (0, 1].
    pub fn from_data(data: &creeer_data::Data) -> Result<Option<Self>, String> {
        use creeer_data::merge::Step;
        let mut found: Option<Self> = None;
        for step in &data.table("rocklaw", "rocklaw.ron").steps {
            if let Step::File { pack, path, text } = step {
                let origin = format!("{pack}: {path}");
                let def: RockLawDef = ron::from_str(text).map_err(|e| format!("{origin}: {e}"))?;
                let law = Self {
                    tensile_divisor: def.tensile_divisor,
                    bending_divisor: def.bending_divisor,
                    shear_divisor: def.shear_divisor,
                    bore_factor: def.bore_factor,
                    hankinson_n: [
                        def.hankinson_n.0,
                        def.hankinson_n.1,
                        def.hankinson_n.2,
                        def.hankinson_n.3,
                    ],
                    g_cross_ratio: def.g_cross_ratio,
                    g_shear_ratio: def.g_shear_ratio,
                    separation_ratio: def.separation_ratio,
                    saw_rip_factor: def.saw_rip_factor,
                    restitution: def.restitution,
                    ground_restitution: def.ground_restitution,
                    bite_across: def.bite_across,
                    bite_with_grain: def.bite_with_grain,
                    flake_thick_share: def.flake_thick_share,
                    flake_aspect: def.flake_aspect,
                    flake_plane_tilt: def.flake_plane_tilt,
                    flake_extent_cap: def.flake_extent_cap,
                    flake_patch_factor: def.flake_patch_factor,
                };
                let ratios = [
                    ("tensile_divisor", law.tensile_divisor),
                    ("bending_divisor", law.bending_divisor),
                    ("shear_divisor", law.shear_divisor),
                    ("bore_factor", law.bore_factor),
                ];
                if let Some((what, _)) = ratios.iter().find(|(_, v)| !(*v > 0.0 && v.is_finite())) {
                    return Err(format!("{origin}: rocklaw {what} must be positive"));
                }
                for (i, n) in law.hankinson_n.iter().enumerate() {
                    if !(1.0..=3.0).contains(n) {
                        return Err(format!(
                            "{origin}: rocklaw hankinson_n[{i}] {n} outside [1, 3]"
                        ));
                    }
                }
                let shares = [
                    ("g_cross_ratio", law.g_cross_ratio),
                    ("g_shear_ratio", law.g_shear_ratio),
                    ("separation_ratio", law.separation_ratio),
                ];
                if let Some((what, v)) = shares
                    .iter()
                    .find(|(_, v)| !(*v > 0.0 && *v <= 100.0 && v.is_finite()))
                {
                    return Err(format!("{origin}: rocklaw {what} {v} outside (0, 100]"));
                }
                if !(law.saw_rip_factor > 0.0 && law.saw_rip_factor <= 1.0) {
                    return Err(format!(
                        "{origin}: rocklaw saw_rip_factor {} outside (0, 1]",
                        law.saw_rip_factor
                    ));
                }
                if !(0.0..=1.0).contains(&law.restitution) {
                    return Err(format!("{origin}: rocklaw restitution outside [0, 1]"));
                }
                if !(0.0..=1.0).contains(&law.ground_restitution) {
                    return Err(format!(
                        "{origin}: rocklaw ground restitution outside [0, 1]"
                    ));
                }
                crate::law::check_bite_flake(
                    [law.bite_across, law.bite_with_grain],
                    [
                        law.flake_thick_share,
                        law.flake_aspect,
                        law.flake_plane_tilt,
                        law.flake_extent_cap,
                        law.flake_patch_factor,
                    ],
                )
                .map_err(|e| format!("{origin}: rocklaw {e}"))?;
                found = Some(law);
            }
        }
        Ok(found)
    }
}
