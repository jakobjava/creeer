//! Reaction and refractory data (G3.2 step 0, docs/research/g3-fire-and-heat.md
//! Appendix C): what a material is made of when it decomposes and burns, and how
//! hot an enclosure material may get. Pack data only (LAWS law 2): a fuel wood, a
//! charcoal or an invented material carries numbers here or nowhere, and the
//! validator in [`Reaction::check`] / [`Refractory::check`] refuses broken rows
//! at load (the `creeer_tools validate` path builds materials the same way).
//!
//! Units are SI. Element and volatile fractions are mass fractions (kg/kg).
//! Heating values are per kg of dry matter. The volatile proxy species are
//! CO, CO2, H2O, H2, CH4 (a stand-in for the whole volatile stream, tars
//! included, research Q2) and N2; char is carbon (C(gr) thermodynamics,
//! research Q4), so at the 500 °C reference the elements must close:
//! in = char yield (pure C) + volatiles x proxy + ash, to 0.01 kg/kg.

use crate::elements;
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

/// Elemental makeup of one kg of dry matter (mass fractions, summing to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elements {
    pub carbon: f64,
    pub hydrogen: f64,
    pub oxygen: f64,
    pub nitrogen: f64,
    pub ash: f64,
}

/// The volatile stream's stand-in composition (mass fractions of the gas yield).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volatiles {
    pub co: f64,
    pub co2: f64,
    pub h2o: f64,
    pub h2: f64,
    pub ch4: f64,
    pub n2: f64,
}

/// How a fuel material decomposes and oxidises (research section 5.2 data).
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    /// Dry elemental composition.
    pub elements: Elements,
    /// Higher (gross) heating value, dry basis (J/kg).
    pub higher_heating_value: f64,
    /// Lower (net) heating value, dry basis (J/kg): HHV minus the latent heat
    /// of the water the hydrogen makes.
    pub lower_heating_value: f64,
    /// Heat of pyrolysis (J/kg dry wood consumed): signed, positive absorbs
    /// heat, negative releases it (wood pyrolysing past ~280 degC is mildly
    /// exothermic, FAO ch. 4; the row's value is fitted in G3.2 step 2).
    pub heat_of_pyrolysis: f64,
    /// Temperature where decomposition starts (K): the one decomposition
    /// truth of a row carrying a reaction. A row without a reaction states
    /// `decomposes` instead; the validator refuses a row carrying both.
    pub pyrolysis_onset: f64,
    /// Surface temperature a flame needs above it to sustain (K, informational:
    /// piloted ignition data, research section 2.1).
    pub ignition_surface: f64,
    /// (temperature K, char mass per kg dry fuel) at that temperature, fitted
    /// to FAO Table 4 for woods; straight between points, constant beyond.
    pub yield_char: Vec<(f64, f64)>,
    /// Char oxidation rate coefficient k(T) = a * T^beta * exp(-E/(R T)) (m/s,
    /// the surface-reaction velocity of the shrinking-core law, creeer_chem
    /// kinetics form). Fitted in G3.2 step 2.
    pub oxidation_a: f64,
    /// The Arrhenius temperature exponent above.
    pub oxidation_beta: f64,
    /// Activation energy (J/mol).
    pub oxidation_activation: f64,
    /// Effective diffusivity through the product ash layer (m2/s), the
    /// shrinking-core product-layer time.
    pub ash_diffusivity: f64,
    /// The volatile stream's proxy composition.
    pub volatiles: Volatiles,
    /// Water the material is born with (kg per kg dry matter): green sapwood
    /// over 1, seasoned timber ~0.12, charcoal as stored ~0.05-0.15.
    pub born_moisture: f64,
    /// Fraction of the dry matter already carbonised at birth (0 for wood,
    /// the fixed-carbon fraction for charcoal).
    pub born_char: f64,
}

/// How hot an enclosure material may get, and what heat does to it (research
/// section 2.4): the service limit anchors its strength curves, the shock
/// gradient is the hot-face to cold-face difference a two-node wall takes
/// before gradient damage starts (G3.2 step 7), and a quartz inversion is
/// (temperature K, fractional volume jump) for stones that carry quartz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refractory {
    pub service_limit: f64,
    pub shock_gradient: f64,
    pub inversion: Option<(f64, f64)>,
}

const SPECIFIC_ENERGY: Dimension = Dimension::ENERGY.div(Dimension::MASS);
const MOLAR_ENERGY: Dimension = Dimension::ENERGY.div(Dimension::AMOUNT);
const DIFFUSIVITY: Dimension = Dimension::LENGTH.pow(2).div(Dimension::TIME);
/// The closure reference temperature (K): 500 degC, mid-table for every fuel.
const REFERENCE_K: f64 = 500.0 + 273.15;

fn quantity(s: &str, d: Dimension) -> Result<f64, String> {
    parse_as(s, d).map_err(|e| format!("{s:?}: {e}"))
}

/// Element mass fraction of one proxy species: `(C, H, O, N)` from the standard
/// atomic weights (`elements`), so the closure books no fitted numbers.
fn species_elements() -> [(f64, f64, f64, f64); 6] {
    let (h, c, n, o) = (
        elements::atomic_weight(1),
        elements::atomic_weight(6),
        elements::atomic_weight(7),
        elements::atomic_weight(8),
    );
    let mix = |c_n: f64, h_n: f64, o_n: f64, n_n: f64| {
        let total = c_n * c + h_n * h + o_n * o + n_n * n;
        (
            c_n * c / total,
            h_n * h / total,
            o_n * o / total,
            n_n * n / total,
        )
    };
    // CO, CO2, H2O, H2, CH4, N2 in Volatiles field order.
    [
        mix(1.0, 0.0, 1.0, 0.0),
        mix(1.0, 0.0, 2.0, 0.0),
        mix(0.0, 2.0, 1.0, 0.0),
        mix(0.0, 2.0, 0.0, 0.0),
        mix(1.0, 4.0, 0.0, 0.0),
        mix(0.0, 0.0, 0.0, 2.0),
    ]
}

impl Reaction {
    /// Char yield (kg per kg dry) at `t` (K): straight between the row's
    /// points, constant beyond them (the curve convention of this crate).
    pub fn yield_at(&self, t: f64) -> f64 {
        let y = &self.yield_char;
        if y.is_empty() || t <= y[0].0 {
            return y.first().map_or(0.0, |p| p.1);
        }
        if t >= y[y.len() - 1].0 {
            return y[y.len() - 1].1;
        }
        let k = y.partition_point(|p| p.0 <= t);
        let ((t0, v0), (t1, v1)) = (y[k - 1], y[k]);
        v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    }

    /// Sums, ordering and the 500 degC element closure (`service` is the row's
    /// refractory limit, if it has one). Every refusal names its quantity.
    pub(crate) fn check(&self, service: Option<f64>) -> Result<(), String> {
        let e = self.elements;
        let v = self.volatiles;
        // Finite first, every numeric field: comparisons written with `<`
        // alone pass silently on NaN (a RON `NaN` in a volatile fraction or
        // the ignition surface used to load clean), and range `contains`
        // only guards the fields it is applied to. Sweep them all, then the
        // range and ordering checks below run on values that cannot be NaN.
        let labelled: [(&str, f64); 22] = [
            ("composition carbon fraction", e.carbon),
            ("composition hydrogen fraction", e.hydrogen),
            ("composition oxygen fraction", e.oxygen),
            ("composition nitrogen fraction", e.nitrogen),
            ("composition ash fraction", e.ash),
            ("volatiles co fraction", v.co),
            ("volatiles co2 fraction", v.co2),
            ("volatiles h2o fraction", v.h2o),
            ("volatiles h2 fraction", v.h2),
            ("volatiles ch4 fraction", v.ch4),
            ("volatiles n2 fraction", v.n2),
            ("higher heating value", self.higher_heating_value),
            ("lower heating value", self.lower_heating_value),
            ("heat of pyrolysis", self.heat_of_pyrolysis),
            ("pyrolysis onset", self.pyrolysis_onset),
            ("ignition surface", self.ignition_surface),
            ("oxidation a", self.oxidation_a),
            ("oxidation beta", self.oxidation_beta),
            ("oxidation activation", self.oxidation_activation),
            ("ash diffusivity", self.ash_diffusivity),
            ("born moisture", self.born_moisture),
            ("born char fraction", self.born_char),
        ];
        if let Some((what, _)) = labelled.iter().find(|(_, x)| !x.is_finite()) {
            return Err(format!("{what} must be finite"));
        }
        if service.is_some_and(|limit| !limit.is_finite()) {
            return Err("service limit must be finite".into());
        }
        if self
            .yield_char
            .iter()
            .any(|p| !p.0.is_finite() || !p.1.is_finite())
        {
            return Err("yield: temperature or fraction must be finite".into());
        }
        let parts = [e.carbon, e.hydrogen, e.oxygen, e.nitrogen, e.ash];
        if parts.iter().any(|x| !(0.0..=1.0).contains(x)) {
            return Err("composition: an element fraction outside [0, 1]".into());
        }
        if (parts.iter().sum::<f64>() - 1.0).abs() > 1e-6 {
            return Err("composition: element fractions must sum to 1".into());
        }
        let proxy = [v.co, v.co2, v.h2o, v.h2, v.ch4, v.n2];
        if proxy.iter().any(|x| !(0.0..=1.0).contains(x))
            || (proxy.iter().sum::<f64>() - 1.0).abs() > 1e-6
        {
            return Err("volatiles: proxy fractions must be in [0, 1] and sum to 1".into());
        }
        let positive = [
            ("higher heating value", self.higher_heating_value),
            ("lower heating value", self.lower_heating_value),
            ("oxidation a", self.oxidation_a),
            ("ash diffusivity", self.ash_diffusivity),
        ];
        if let Some((what, _)) = positive.iter().find(|(_, x)| !(*x > 0.0 && x.is_finite())) {
            return Err(format!("{what} must be positive"));
        }
        if self.lower_heating_value > self.higher_heating_value {
            return Err("lower heating value above the higher one".into());
        }
        if !self.heat_of_pyrolysis.is_finite() || !self.oxidation_beta.is_finite() {
            return Err("reaction heats must be finite".into());
        }
        if !(self.oxidation_activation >= 0.0 && self.oxidation_activation.is_finite()) {
            return Err("oxidation activation must not be negative".into());
        }
        if self.yield_char.len() < 2
            || self.yield_char.iter().any(|p| p.0 <= 0.0)
            || self.yield_char.windows(2).any(|w| w[1].0 <= w[0].0)
            || self.yield_char.iter().any(|p| !(0.0..=1.0).contains(&p.1))
            || self.yield_char.windows(2).any(|w| w[1].1 > w[0].1)
        {
            return Err(
                "yield: char yield needs rising temperatures, fractions in [0, 1], \
                 and must not rise with temperature"
                    .into(),
            );
        }
        if !(self.born_moisture >= 0.0 && self.born_moisture.is_finite()) {
            return Err("born moisture must not be negative".into());
        }
        if !(0.0..=1.0).contains(&self.born_char) {
            return Err("born char fraction outside [0, 1]".into());
        }
        if self.pyrolysis_onset <= 0.0 || !self.pyrolysis_onset.is_finite() {
            return Err("pyrolysis onset must be a positive temperature".into());
        }
        if let Some(limit) = service
            && !(self.pyrolysis_onset < limit)
        {
            return Err("pyrolysis onset not below the service limit".into());
        }
        if !(self.ignition_surface >= self.pyrolysis_onset) {
            return Err("ignition surface below the pyrolysis onset".into());
        }
        // Element closure at 500 degC: in = char (pure C) + volatiles + ash.
        let yield_at_ref = self.yield_at(REFERENCE_K);
        let gas = 1.0 - yield_at_ref - e.ash;
        if !(gas >= 0.0) {
            return Err("balance: char yield plus ash exceeds the dry mass".into());
        }
        let species = species_elements();
        let out: [f64; 4] = std::array::from_fn(|slot| {
            let mut sum = if slot == 0 { yield_at_ref } else { 0.0 };
            for (frac, sp) in proxy.iter().zip(&species) {
                let element = [sp.0, sp.1, sp.2, sp.3][slot];
                sum += gas * frac * element;
            }
            sum
        });
        let into = [e.carbon, e.hydrogen, e.oxygen, e.nitrogen];
        if out.iter().zip(&into).any(|(o, i)| !((o - i).abs() <= 0.01)) {
            return Err(format!(
                "element balance at 500 degC does not close: in {into:?}, \
                 out char+volatiles {out:?} (kg/kg)"
            ));
        }
        Ok(())
    }
}

impl Refractory {
    pub(crate) fn check(&self) -> Result<(), String> {
        // Finite and positive: `> 0` alone admits +inf, and admits nothing
        // about NaN beyond failing the comparison.
        if !self.service_limit.is_finite()
            || !self.shock_gradient.is_finite()
            || self.service_limit <= 0.0
            || self.shock_gradient <= 0.0
        {
            return Err(
                "refractory: service limit and shock gradient must be finite and positive"
                    .into(),
            );
        }
        if let Some((at, growth)) = self.inversion
            && !(at.is_finite()
                && growth.is_finite()
                && at > 0.0
                && at <= self.service_limit
                && (0.0..=0.5).contains(&growth)
                && growth > 0.0)
        {
            return Err("refractory: inversion temperature or volume jump out of range".into());
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ElementsDef {
    carbon: f64,
    hydrogen: f64,
    oxygen: f64,
    nitrogen: f64,
    ash: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VolatilesDef {
    co: f64,
    co2: f64,
    h2o: f64,
    h2: f64,
    ch4: f64,
    n2: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReactionDef {
    elements: ElementsDef,
    higher_heating_value: String,
    lower_heating_value: String,
    heat_of_pyrolysis: String,
    pyrolysis_onset: String,
    ignition_surface: String,
    yield_char: Vec<(String, f64)>,
    /// (a in m/s, beta dimensionless, activation energy).
    oxidation: (f64, f64, String),
    ash_diffusivity: String,
    volatiles: VolatilesDef,
    born_moisture: f64,
    born_char: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RefractoryDef {
    service_limit: String,
    shock_gradient: String,
    #[serde(default)]
    inversion: Option<(String, f64)>,
}

impl ReactionDef {
    pub(crate) fn build(self) -> Result<Reaction, String> {
        let yield_char = self
            .yield_char
            .iter()
            .map(|(t, frac)| Ok((quantity(t, Dimension::TEMPERATURE)?, *frac)))
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Reaction {
            elements: Elements {
                carbon: self.elements.carbon,
                hydrogen: self.elements.hydrogen,
                oxygen: self.elements.oxygen,
                nitrogen: self.elements.nitrogen,
                ash: self.elements.ash,
            },
            higher_heating_value: quantity(&self.higher_heating_value, SPECIFIC_ENERGY)?,
            lower_heating_value: quantity(&self.lower_heating_value, SPECIFIC_ENERGY)?,
            heat_of_pyrolysis: quantity(&self.heat_of_pyrolysis, SPECIFIC_ENERGY)?,
            pyrolysis_onset: quantity(&self.pyrolysis_onset, Dimension::TEMPERATURE)?,
            ignition_surface: quantity(&self.ignition_surface, Dimension::TEMPERATURE)?,
            yield_char,
            oxidation_a: self.oxidation.0,
            oxidation_beta: self.oxidation.1,
            oxidation_activation: quantity(&self.oxidation.2, MOLAR_ENERGY)?,
            ash_diffusivity: quantity(&self.ash_diffusivity, DIFFUSIVITY)?,
            volatiles: Volatiles {
                co: self.volatiles.co,
                co2: self.volatiles.co2,
                h2o: self.volatiles.h2o,
                h2: self.volatiles.h2,
                ch4: self.volatiles.ch4,
                n2: self.volatiles.n2,
            },
            born_moisture: self.born_moisture,
            born_char: self.born_char,
        })
    }
}

impl RefractoryDef {
    pub(crate) fn build(self) -> Result<Refractory, String> {
        Ok(Refractory {
            service_limit: quantity(&self.service_limit, Dimension::TEMPERATURE)?,
            shock_gradient: quantity(&self.shock_gradient, Dimension::TEMPERATURE)?,
            inversion: self
                .inversion
                .map(|(t, growth)| Ok::<_, String>((quantity(&t, Dimension::TEMPERATURE)?, growth)))
                .transpose()?,
        })
    }
}
