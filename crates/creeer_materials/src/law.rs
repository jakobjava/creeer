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

    /// The cohesive process-zone length (m) for splitting: `E·G_c/t²` across the
    /// grain. At a bond scale far below this the response is mesh-size dependent,
    /// so the validator requires it in a sane band (research §3.2).
    pub fn process_zone(&self) -> Option<f64> {
        let e = self.e_perp.or(self.e_par)?;
        let t = self.f_t_perp;
        (t > 0.0).then_some(e * self.g_split / (t * t))
    }
}

/// One pack row's law fields, parsed to SI; carried on the `Material`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LawFields {
    /// Across-grain Young's modulus (Pa), if the row states one.
    pub e_perp: Option<f64>,
    /// Tensile strength along the grain (Pa).
    pub f_t_par: f64,
    /// Tensile strength across the grain (Pa).
    pub f_t_perp: f64,
    /// Compressive strength along the grain (Pa).
    pub f_c_par: f64,
    /// Compressive strength across the grain (Pa).
    pub f_c_perp: f64,
    /// Bending strength along the grain (Pa).
    pub f_m_par: f64,
    /// Shear strength parallel to the grain (Pa).
    pub f_v: f64,
    /// Hankinson exponents `[tension, compression, bending, shear]`.
    pub hankinson_n: [f64; 4],
    /// Mode-I fracture energy splitting along the grain (J/m²).
    pub g_split: f64,
    /// Fracture energy across the grain (J/m²).
    pub g_cross: f64,
    /// Fracture energy in shear (J/m²).
    pub g_shear: f64,
    /// Atkins separation work along the grain (J/m²).
    pub r_par: f64,
    /// Atkins separation work across the grain (J/m²).
    pub r_perp: f64,
    /// Shear-plane flow stress along the grain (Pa).
    pub tau_par: f64,
    /// Shear-plane flow stress across the grain (Pa).
    pub tau_perp: f64,
    /// Indentation hardness (Pa).
    pub hardness: f64,
    /// Gross hand-sawing specific energy across the grain (J/m³).
    pub u_saw: f64,
    /// Boring specific energy (J/m³).
    pub u_bore: f64,
    /// Border share between ripping and cross sawing (0..1].
    pub saw_rip_factor: f64,
    /// Coefficient of restitution at low speed (0..1).
    pub restitution: f64,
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
}

const FRACTURE: Dimension = Dimension::ENERGY.div(Dimension::AREA);
const SPECIFIC_ENERGY_VOL: Dimension = Dimension::ENERGY.div(Dimension::VOLUME);

impl LawDef {
    pub(crate) fn build(self) -> Result<LawFields, String> {
        let pressure =
            |s: &str| parse_as(s, Dimension::PRESSURE).map_err(|e| format!("{s:?}: {e}"));
        let fracture = |s: &str| parse_as(s, FRACTURE).map_err(|e| format!("{s:?}: {e}"));
        let specific =
            |s: &str| parse_as(s, SPECIFIC_ENERGY_VOL).map_err(|e| format!("{s:?}: {e}"));
        Ok(LawFields {
            e_perp: self.e_perp.map(|s| pressure(&s)).transpose()?,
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
        })
    }
}

impl LawFields {
    /// Ranges and ordering every law must satisfy (the validator's law half).
    /// `e_par` is the row's Young's modulus at 20 °C; a wood must state `e_perp`.
    pub(crate) fn check(&self, e_par: f64, wood: bool) -> Result<(), String> {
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
        if wood && self.e_perp.is_none() {
            return Err("law: a wood must state its across-grain modulus e_perp".into());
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
