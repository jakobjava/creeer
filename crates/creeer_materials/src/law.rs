//! One material law per material id (LAWS law 2, ARCHITECTURE §1.2): the damage,
//! cutting and contact numbers the solvers read, from pack data only. The engineering
//! `Material` keeps the thermal/chemical/curve data; its `law` is the same row's
//! mechanical view, built by [`crate::engineering::Material::law`].
//!
//! Units are SI throughout. Strengths are mean values (a real piece breaks at its
//! own strength), never characteristic design values, except where a row's sources
//! say otherwise. Fracture energies are stored directly per crack system, never
//! derived from a scalar modulus (research §3.2: the K→G conversion is off by
//! tens of times either way).

use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

/// The damage/cutting/contact view of one material (ARCHITECTURE §1.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatterLaw {
    /// Density (kg/m³).
    pub density: f64,
    /// Young's modulus along the grain (Pa); the only modulus for an isotropic solid.
    pub e_par: Option<f64>,
    /// Young's modulus across the grain (Pa). `None` only where no measurement is
    /// carried yet (terrain rocks: see `docs/future-improvements.md`).
    pub e_perp: Option<f64>,
    /// Shear modulus in the grain plane (Pa).
    pub g_par: Option<f64>,
    /// Tensile strength along the grain (Pa).
    pub f_t_par: f64,
    /// Tensile strength across the grain (Pa).
    pub f_t_perp: f64,
    /// Compressive strength along the grain (Pa).
    pub f_c_par: f64,
    /// Compressive strength across the grain (Pa): a wood's `across`, what an edge
    /// driven into it crushes first.
    pub f_c_perp: f64,
    /// Bending strength along the grain (Pa).
    pub f_m_par: f64,
    /// Shear strength parallel to the grain (Pa).
    pub f_v: f64,
    /// Hankinson exponents `[tension, compression, bending, shear]`: the strength
    /// at grain angle θ is `P·Q / (P·sinⁿθ + Q·cosⁿθ)` for the mode's parallel
    /// strength P and perpendicular strength Q (Wood Handbook §5).
    pub hankinson_n: [f64; 4],
    /// Mode-I fracture energy splitting along the grain (J/m²).
    pub g_split: f64,
    /// Fracture energy opening a crack across the grain (J/m²).
    pub g_cross: f64,
    /// Fracture energy in shear along the grain (J/m²).
    pub g_shear: f64,
    /// Atkins separation work cutting along the grain (J/m²).
    pub r_par: f64,
    /// Atkins separation work cutting across the grain (J/m²).
    pub r_perp: f64,
    /// Shear-plane flow stress cutting along the grain (Pa).
    pub tau_par: f64,
    /// Shear-plane flow stress cutting across the grain (Pa).
    pub tau_perp: f64,
    /// Indentation hardness (Pa): a rock's minerals' mean, a wood's Janka load over
    /// the Janka ball's projected area, a metal's Vickers number.
    pub hardness: f64,
    /// Gross hand-sawing specific energy across the grain (J/m³): what a stroke's
    /// whole energy costs per volume of kerf (ADR-0048).
    pub u_saw: f64,
    /// Boring specific energy (J/m³).
    pub u_bore: f64,
    /// Ripping along the grain costs this share of the cross-grain sawing energy.
    pub saw_rip_factor: f64,
    /// Coefficient of restitution at low speed (0: no bounce, 1: elastic); the
    /// contact kernel combines two surfaces by their minimum.
    pub restitution: f64,
    /// Yield strength at 20 °C (Pa), the ductile set the beam solver reads.
    pub yield_strength: f64,
    /// Ultimate tensile strength at 20 °C (Pa).
    pub ultimate: f64,
    /// Plastic strain at break.
    pub elongation: f64,
    /// Crystal grain size (m) where the material has grains (a rock's `Breaks`).
    pub grain_size: Option<f64>,
    /// Bark thickness (m) where this wood grows bark (a green wood's layer
    /// outside its sapwood); `None` on sawn timber and every non-wood. The
    /// flora tables state the same thickness per species; the materials
    /// tests hold the two equal (one number, checked twice).
    pub bark_thickness: Option<f64>,
    /// Work to separate bark from sapwood along the cambium (J/m²), a fresh
    /// slipping stem; frozen bark costs an order more (season is not
    /// simulated, research `g3-hand-lumber.md` §1.1).
    pub bark_separation: Option<f64>,
    // The bast material this wood's bark is laid as lives on the `Material`
    // row (`Material::bark_material`), not here: a law stays `Copy` handing
    // out of its row for every contact, and an id is identity, not a number.
}

impl MatterLaw {
    /// The strength at grain angle `theta` (rad from the grain) for a mode with
    /// parallel strength `par`, perpendicular strength `perp` and Hankinson
    /// exponent `n` (Wood Handbook §5): `P·Q / (P·sinⁿθ + Q·cosⁿθ)`.
    pub fn hankinson(par: f64, perp: f64, n: f64, theta: f64) -> f64 {
        let (s, c) = (
            creeer_math::det::sin(theta).abs(),
            creeer_math::det::cos(theta).abs(),
        );
        let denom = par * creeer_math::det::pow(s, n) + perp * creeer_math::det::pow(c, n);
        if denom <= 0.0 {
            return 0.0;
        }
        par * perp / denom
    }

    /// This law's tensile strength at grain angle `theta` (rad).
    pub fn tensile_at(&self, theta: f64) -> f64 {
        Self::hankinson(self.f_t_par, self.f_t_perp, self.hankinson_n[0], theta)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LawDef {
    #[serde(default)]
    e_perp: Option<String>,
    f_t_par: String,
    f_t_perp: String,
    f_c_par: String,
    f_c_perp: String,
    f_m_par: String,
    f_v: String,
    hankinson_n: (f64, f64, f64, f64),
    g_split: String,
    g_cross: String,
    g_shear: String,
    r_par: String,
    r_perp: String,
    tau_par: String,
    tau_perp: String,
    hardness: String,
    u_saw: String,
    u_bore: String,
    saw_rip_factor: f64,
    restitution: f64,
    /// Bark thickness (m as a length string) and separation energy (J/m²);
    /// a wood states both or none (the bast id is the row's, in
    /// `engineering::MaterialDef`).
    #[serde(default)]
    bark_thickness: Option<String>,
    #[serde(default)]
    bark_separation: Option<String>,
}

/// A row's curve-derived values its law is completed with (density, the
/// room-temperature moduli and ductile set, and whether it is a wood).
pub(crate) struct LawBase {
    pub density: f64,
    pub e_par: f64,
    pub g_par: f64,
    pub yield_strength: f64,
    pub ultimate: f64,
    pub elongation: f64,
    pub wood: bool,
}

const FRACTURE: Dimension = Dimension::ENERGY.div(Dimension::AREA);
const SPECIFIC_ENERGY_VOL: Dimension = Dimension::ENERGY.div(Dimension::VOLUME);

impl LawDef {
    /// The row's law, completed with its density and room-temperature curves.
    /// A wood must state `e_perp`; any other kind takes it equal to `e_par`
    /// (isotropic) where the row states none.
    pub(crate) fn build(self, base: LawBase) -> Result<MatterLaw, String> {
        let LawBase {
            density,
            e_par,
            g_par,
            yield_strength,
            ultimate,
            elongation,
            wood,
        } = base;
        let pressure =
            |s: &str| parse_as(s, Dimension::PRESSURE).map_err(|e| format!("{s:?}: {e}"));
        let fracture = |s: &str| parse_as(s, FRACTURE).map_err(|e| format!("{s:?}: {e}"));
        let specific =
            |s: &str| parse_as(s, SPECIFIC_ENERGY_VOL).map_err(|e| format!("{s:?}: {e}"));
        let e_perp = self.e_perp.map(|s| pressure(&s)).transpose()?;
        if wood && e_perp.is_none() {
            return Err("law: a wood must state its across-grain modulus e_perp".into());
        }
        Ok(MatterLaw {
            density,
            e_par: Some(e_par),
            e_perp: Some(e_perp.unwrap_or(e_par)),
            g_par: Some(g_par),
            f_t_par: pressure(&self.f_t_par)?,
            f_t_perp: pressure(&self.f_t_perp)?,
            f_c_par: pressure(&self.f_c_par)?,
            f_c_perp: pressure(&self.f_c_perp)?,
            f_m_par: pressure(&self.f_m_par)?,
            f_v: pressure(&self.f_v)?,
            hankinson_n: [
                self.hankinson_n.0,
                self.hankinson_n.1,
                self.hankinson_n.2,
                self.hankinson_n.3,
            ],
            g_split: fracture(&self.g_split)?,
            g_cross: fracture(&self.g_cross)?,
            g_shear: fracture(&self.g_shear)?,
            r_par: fracture(&self.r_par)?,
            r_perp: fracture(&self.r_perp)?,
            tau_par: pressure(&self.tau_par)?,
            tau_perp: pressure(&self.tau_perp)?,
            hardness: pressure(&self.hardness)?,
            u_saw: specific(&self.u_saw)?,
            u_bore: specific(&self.u_bore)?,
            saw_rip_factor: self.saw_rip_factor,
            restitution: self.restitution,
            yield_strength,
            ultimate,
            elongation,
            grain_size: None,
            bark_thickness: self
                .bark_thickness
                .map(|s| parse_as(&s, Dimension::LENGTH).map_err(|e| format!("{s:?}: {e}")))
                .transpose()?,
            bark_separation: self.bark_separation.map(|s| fracture(&s)).transpose()?,
        })
    }
}

impl MatterLaw {
    /// Ranges and ordering every engineering law must satisfy (the validator's
    /// law half; a wood's stated `e_perp` is required at build, above).
    pub(crate) fn check(&self) -> Result<(), String> {
        let e_par = self.e_par.unwrap_or(0.0);
        let positive = [
            ("e_par", e_par),
            ("f_t_par", self.f_t_par),
            ("f_t_perp", self.f_t_perp),
            ("f_c_par", self.f_c_par),
            ("f_c_perp", self.f_c_perp),
            ("f_m_par", self.f_m_par),
            ("f_v", self.f_v),
            ("g_split", self.g_split),
            ("g_cross", self.g_cross),
            ("g_shear", self.g_shear),
            ("r_par", self.r_par),
            ("r_perp", self.r_perp),
            ("tau_par", self.tau_par),
            ("tau_perp", self.tau_perp),
            ("hardness", self.hardness),
            ("u_saw", self.u_saw),
            ("u_bore", self.u_bore),
        ];
        if let Some((what, _)) = positive.iter().find(|(_, v)| !(*v > 0.0 && v.is_finite())) {
            return Err(format!("law: {what} must be positive"));
        }
        if let Some(e_perp) = self.e_perp
            && !(e_perp > 0.0 && e_perp <= e_par * (1.0 + 1e-9))
        {
            return Err("law: e_perp must lie in (0, e_par]".into());
        }
        if self.f_t_perp > self.f_t_par {
            return Err("law: tensile strength across the grain above along it".into());
        }
        if self.f_c_perp > self.f_c_par {
            return Err("law: compressive strength across the grain above along it".into());
        }
        if self.hankinson_n.iter().any(|n| !(1.0..=3.0).contains(n)) {
            return Err("law: a Hankinson exponent outside [1, 3]".into());
        }
        if !(0.0..=1.0).contains(&self.restitution) {
            return Err("law: restitution outside [0, 1]".into());
        }
        if !(self.saw_rip_factor > 0.0 && self.saw_rip_factor <= 1.0) {
            return Err("law: saw rip factor outside (0, 1]".into());
        }
        // Bark: thickness and separation stated together or not at all (the
        // row's bast id joins them in `engineering::check`). The thickness ceiling (50 mm) is more than double the thickest
        // pack row (oak, 20 mm) and still below the smallest stem radius the
        // flora grows (birch, dbh 140 mm): a larger value is a unit slip,
        // not bark. Separation is fresh slipping cambium (1-20 J/m^2 in the
        // research band); 1000 J/m^2 admits frozen bark with room to spare
        // and still refuses a mis-scaled energy.
        match (self.bark_thickness, self.bark_separation) {
            (None, None) => {}
            (Some(t), Some(g)) => {
                if !(t > 0.0 && t <= 0.05 && t.is_finite()) {
                    return Err(format!("law: bark thickness {t} m outside (0, 0.05] m"));
                }
                if !(g > 0.0 && g <= 1000.0 && g.is_finite()) {
                    return Err(format!(
                        "law: bark separation {g} J/m^2 outside (0, 1000] J/m^2"
                    ));
                }
            }
            _ => {
                return Err(
                    "law: bark thickness and separation stated together or not at all".into(),
                );
            }
        }
        // Process zone (research §3.2): at cell scale (cm–dm) it must neither
        // vanish (a bond would snap mesh-dependently) nor span metres.
        let e_perp = self.e_perp.unwrap_or(e_par);
        let zone = e_perp * self.g_split / (self.f_t_perp * self.f_t_perp);
        if !(1e-6..=10.0).contains(&zone) {
            return Err(format!(
                "law: splitting process zone {zone:.3e} m outside [1e-6, 10] m"
            ));
        }
        Ok(())
    }
}

/// Room temperature (K) for the ductile set and moduli a law reports.
pub(crate) const ROOM: f64 = 20.0 + 273.15;

/// How a terrain rock with no engineering row gets its law from its measured
/// compressive strength (`data/rocklaw.ron`): pack ratios with sources, read by
/// the sim's rock-law synthesis. Absent file: no synthesised law (refused).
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
    /// Low-speed restitution of rock on ground (0..1).
    pub restitution: f64,
    /// Soil's rebound against fixed ground (0..1).
    pub ground_restitution: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RockLawDef {
    tensile_divisor: f64,
    bending_divisor: f64,
    shear_divisor: f64,
    bore_factor: f64,
    restitution: f64,
    ground_restitution: f64,
    #[serde(rename = "sources")]
    _sources: String,
}

impl RockLaw {
    /// The merged rock-law ratios of every pack (`rocklaw.ron`, later packs win),
    /// or `None` where no pack states one.
    ///
    /// # Errors
    /// If a file does not parse or a ratio is outside its sane range.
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
                    restitution: def.restitution,
                    ground_restitution: def.ground_restitution,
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
                if !(0.0..=1.0).contains(&law.restitution) {
                    return Err(format!("{origin}: rocklaw restitution outside [0, 1]"));
                }
                if !(0.0..=1.0).contains(&law.ground_restitution) {
                    return Err(format!(
                        "{origin}: rocklaw ground restitution outside [0, 1]"
                    ));
                }
                found = Some(law);
            }
        }
        Ok(found)
    }
}
