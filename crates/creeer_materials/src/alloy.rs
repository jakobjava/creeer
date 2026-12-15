//! Alloy law synthesis (G3.2 S6, ADR-0056 addendum; research sections
//! 1.9/1.10): a cast solid's [`MatterLaw`] derived from pack data alone —
//! its composition (base + solute mass shares), its porosity (measured
//! cast density against the sound density) and its cooling rate at the
//! solidus (recorded at freezing). No alloy is named in code: a family is
//! two constituent material ids and property curves against solute
//! percent (`data/materials/alloy_curves.ron`); E barely moves with
//! porosity while yield/UTS/elongation fall by the porosity curves, and
//! grain refinement adds the Hall-Petch bump curve. Units SI throughout;
//! every estimated number is flagged in the data file where it stands.

use crate::curve::Curve;
use crate::engineering::Melting;
use crate::law::MatterLaw;
use creeer_data::Data;
use creeer_data::merge::Step;
#[path = "alloy_def.rs"]
mod def;
#[path = "hot.rs"]
pub mod hot;
pub use hot::{HotEntry, HotWork};
use def::{AlloyDef, curve_of};

/// One alloy family's property curves against composition and cooling.
#[derive(Clone, Debug, PartialEq)]
pub struct AlloyFamily {
    /// Family id, also the born solid's material-string stem (`"Cu-Sn"`).
    pub id: String,
    /// Base constituent material id (the majority metal's row).
    pub base: String,
    /// Solute constituent material id (the alloying metal's row).
    pub solute: String,
    /// Sound density (kg/m^3) against solute mass percent. Its point
    /// range is the family's composition domain (see `family_for`).
    pub density: Curve,
    /// Liquid density (kg/m^3) at pouring heat against solute percent:
    /// the casting fill book's liquid volume per kilogram.
    pub liquid_density: Curve,
    /// Young's modulus (Pa) against solute percent.
    pub youngs: Curve,
    /// Shear modulus (Pa) against solute percent.
    pub shear: Curve,
    /// Yield strength (Pa, sound, at the curve's reference grain) percent.
    pub yield_strength: Curve,
    /// Ultimate tensile strength (Pa) against solute percent.
    pub ultimate: Curve,
    /// Elongation at break (fraction) against solute percent.
    pub elongation: Curve,
    /// Indentation hardness (Pa) against solute percent.
    pub hardness: Curve,
    /// Ductile fracture energy (J/m^2) against solute percent.
    pub fracture: Curve,
    /// Solidus (K) against solute percent.
    pub solidus: Curve,
    /// Liquidus (K) against solute percent.
    pub liquidus: Curve,
    /// Latent heat of fusion (J/kg) against solute percent.
    pub latent: Curve,
    /// Linear solidification shrinkage (fraction) against solute percent:
    /// the born casting's cells are the cavity shrunk by this share.
    pub shrinkage: Curve,
    /// Low-speed restitution of the cast metal (0..1).
    pub restitution: f64,
    /// Misrun refusal share: a filling front with solid fraction above
    /// this at a temperature below the liquidus cannot advance (estimate).
    pub misrun_fraction: f64,
    /// Secondary dendrite arm spacing (m) against cooling rate (K/s).
    pub das: Curve,
    /// Grain size (m) against DAS (m).
    pub grain: Curve,
    /// Hall-Petch yield bump (Pa) against grain size (m).
    pub hall_petch: Curve,
    /// Where the family's numbers come from.
    pub sources: String,
}

/// Porosity knockdown factors (all families): value at porosity fraction
/// `p` (void volume share) multiplies the sound property.
#[derive(Clone, Debug, PartialEq)]
pub struct PorosityCurves {
    pub youngs_factor: Curve,
    pub yield_factor: Curve,
    pub ultimate_factor: Curve,
    pub elongation_factor: Curve,
    pub hardness_factor: Curve,
    pub fracture_factor: Curve,
}

impl PorosityCurves {
    fn identity() -> Self {
        let one = || Curve::constant(1.0);
        Self {
            youngs_factor: one(),
            yield_factor: one(),
            ultimate_factor: one(),
            elongation_factor: one(),
            hardness_factor: one(),
            fracture_factor: one(),
        }
    }
}

impl Default for PorosityCurves {
    /// Identity factors (a pack stating none resolves no family anyway).
    fn default() -> Self {
        Self::identity()
    }
}

/// Every alloy family of the packs, merged by family id (a later pack's
/// family replaces the same id; its porosity/Niyama blocks replace only
/// where stated — the merge shape `rocklaw` uses for one file, here per
/// family so a pack can add brass without restating bronze).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlloyTable {
    families: Vec<AlloyFamily>,
    porosity: PorosityCurves,
    niyama_critical: Option<Curve>,
    hot: Vec<HotEntry>,
}

/// The shipped alloy curves, compiled in for tests and tools (the
/// `MaterialTable::reference` precedent).
const REFERENCE: &str = include_str!("../../../data/materials/alloy_curves.ron");

impl AlloyTable {
    /// The alloy curves of every pack (`materials/alloy_curves.ron`).
    /// No pack stating one reads as an empty table (no family resolves).
    ///
    /// # Errors
    /// If a file does not parse or a curve is outside its stated range.
    pub fn from_data(data: &Data) -> Result<Self, String> {
        let mut table = Self::default();
        for step in &data
            .table("alloy_curves", "materials/alloy_curves.ron")
            .steps
        {
            if let Step::File { pack, path, text } = step {
                let origin = format!("{pack}: {path}");
                let def: AlloyDef = ron::from_str(text).map_err(|e| format!("{origin}: {e}"))?;
                table.absorb(def, &origin)?;
            }
        }
        Ok(table)
    }

    /// One file's alloy curves (`parse` for tests and tools).
    ///
    /// # Errors
    /// As [`Self::from_data`].
    pub fn parse(text: &str) -> Result<Self, String> {
        let def: AlloyDef = ron::from_str(text).map_err(|e| format!("alloy_curves: {e}"))?;
        let mut table = Self::default();
        table.absorb(def, "alloy_curves")?;
        Ok(table)
    }

    /// The shipped alloy curves.
    ///
    /// # Panics
    /// If the shipped data is broken (a test keeps it whole).
    pub fn reference() -> Self {
        Self::parse(REFERENCE).expect("the shipped alloy curves parse")
    }

    fn absorb(&mut self, def: AlloyDef, origin: &str) -> Result<(), String> {
        for fam in def.families {
            let built = fam.build().map_err(|e| format!("{origin}: {e}"))?;
            match self.families.iter_mut().find(|f| f.id == built.id) {
                Some(slot) => *slot = built,
                None => self.families.push(built),
            }
        }
        if let Some(p) = def.porosity {
            self.porosity = p.build().map_err(|e| format!("{origin}: {e}"))?;
        }
        if let Some(points) = def.niyama_critical {
            self.niyama_critical = Some(
                curve_of(points, "niyama_critical", 0.0, 1.0e6)
                    .map_err(|e| format!("{origin}: {e}"))?,
            );
        }
        if let Some(entries) = def.hot_flow {
            for entry in entries {
                let built = entry.build().map_err(|e| format!("{origin}: {e}"))?;
                match self.hot.iter_mut().find(|h| h.id == built.id) {
                    Some(slot) => *slot = built,
                    None => self.hot.push(built),
                }
            }
        }
        Ok(())
    }

    /// The porosity curves (identity where no pack states any).
    fn porosity_curves(&self) -> &PorosityCurves {
        &self.porosity
    }

    /// The hot-flow entry of a material or family id, if packs state one.
    pub fn hot_entry(&self, id: &str) -> Option<&HotEntry> {
        self.hot.iter().find(|h| h.id == id)
    }

    /// The family a composition belongs to and its solute percent, where
    /// the base+solute pair carries essentially all the mass (other
    /// constituents under 0.1 % read as the pair, renormalised).
    pub fn family_for(&self, composition: &[(String, f64)]) -> Option<(String, f64)> {
        let share = |name: &str| {
            composition
                .iter()
                .filter(|(n, _)| n == name)
                .map(|(_, f)| f)
                .sum::<f64>()
        };
        for family in &self.families {
            let (base, solute) = (share(&family.base), share(&family.solute));
            let total: f64 = composition.iter().map(|(_, f)| f).sum();
            if base + solute > 0.0 && base + solute >= 0.999 * total {
                let pct = 100.0 * solute / (base + solute);
                // Domain rule (round-1 item 6): synthesis outside the
                // family's curve domain refuses instead of silently
                // clamping to the end values — a 25 % Sn bronze must not
                // read as 12 % under the name Cu-Sn-25.
                let points = family.density.points();
                let (lo, hi) = (
                    points.first().map_or(0.0, |p| p.0),
                    points.last().map_or(0.0, |p| p.0),
                );
                if (lo..=hi).contains(&pct) {
                    return Some((family.id.clone(), pct));
                }
                return None;
            }
        }
        None
    }

    /// Whether `composition` is pair-dominated by a family but its solute
    /// percent lies outside that family's curve domain: synthesis and
    /// birth refuse loudly there (round-1 item 6), decidable by callers
    /// before any fallback could quietly substitute other values.
    pub fn family_domain_refused(&self, composition: &[(String, f64)]) -> bool {
        if self.family_for(composition).is_some() {
            return false;
        }
        let share = |name: &str| {
            composition
                .iter()
                .filter(|(n, _)| n == name)
                .map(|(_, f)| f)
                .sum::<f64>()
        };
        let total: f64 = composition.iter().map(|(_, f)| f).sum();
        self.families.iter().any(|family| {
            let (base, solute) = (share(&family.base), share(&family.solute));
            base + solute > 0.0 && base + solute >= 0.999 * total
        })
    }

    /// The liquid density (kg/m^3) of a composition at pouring heat.
    pub fn liquid_density(&self, composition: &[(String, f64)]) -> Option<f64> {
        let (family, pct) = self.family(composition)?;
        Some(family.liquid_density.at(pct))
    }

    fn family(&self, composition: &[(String, f64)]) -> Option<(&AlloyFamily, f64)> {
        let (id, pct) = self.family_for(composition)?;
        self.families.iter().find(|f| f.id == id).map(|f| (f, pct))
    }

    /// The sound (zero-porosity) density (kg/m^3) of a composition.
    pub fn sound_density(&self, composition: &[(String, f64)]) -> Option<f64> {
        let (family, pct) = self.family(composition)?;
        Some(family.density.at(pct))
    }

    /// The alloy melting interval of a composition (data curves, the wide
    /// Cu-Sn range — not the S1 mixed-row weighted melt).
    pub fn melting(&self, composition: &[(String, f64)]) -> Option<Melting> {
        let (family, pct) = self.family(composition)?;
        Some(Melting {
            solidus: family.solidus.at(pct),
            liquidus: family.liquidus.at(pct),
            latent_heat: family.latent.at(pct),
        })
    }

    /// The linear shrinkage fraction of a composition (born-cell scaling).
    pub fn shrinkage_linear(&self, composition: &[(String, f64)]) -> Option<f64> {
        let (family, pct) = self.family(composition)?;
        Some(family.shrinkage.at(pct))
    }

    /// The family's misrun fraction for a composition (front refusal).
    pub fn misrun_fraction(&self, composition: &[(String, f64)]) -> Option<f64> {
        self.family(composition).map(|(f, _)| f.misrun_fraction)
    }

    /// Whether riser feeding is open at this cooling rate and thermal
    /// gradient, by the pack's Niyama-style critical curve: feeding works
    /// while `gradient_k_m / sqrt(cooling_k_s)` exceeds the critical value
    /// at that cooling rate (estimate, flagged in the data). No stated
    /// curve: feeding follows the modulus check alone.
    pub fn feeding_open(&self, cooling_k_s: f64, gradient_k_m: f64) -> bool {
        let Some(curve) = &self.niyama_critical else {
            return true;
        };
        if cooling_k_s <= 0.0 {
            return true;
        }
        gradient_k_m / cooling_k_s.sqrt() >= curve.at(cooling_k_s)
    }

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
            yield_strength,
            ultimate,
            elongation: (family.elongation.at(pct) * por.elongation_factor.at(porosity)).max(0.0),
            grain_size,
            bark_thickness: None,
            bark_separation: None,
        })
    }
}

#[cfg(test)]
#[path = "alloy_tests.rs"]
mod alloy_tests;
