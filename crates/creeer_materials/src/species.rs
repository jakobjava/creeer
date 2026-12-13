//! Chemical species and their thermodynamics (F6.5): NASA-9 polynomials for each species'
//! heat capacity, enthalpy and entropy in its standard state (1 bar), from NASA Glenn's
//! database (`data/chemistry/species.ron`: the CEA program's thermo.inp; McBride, Zehe &
//! Gordon, NASA/TP-2002-211556), 200 K to 6000 K (20,000 K for many gases).
//! c_p/R = a₁T⁻² + a₂T⁻¹ + a₃ + a₄T + a₅T² + a₆T³ + a₇T⁴,
//! H/RT = −a₁T⁻² + a₂T⁻¹ ln T + a₃ + a₄T/2 + a₅T²/3 + a₆T³/4 + a₇T⁴/5 + b₁/T,
//! S/R = −a₁T⁻²/2 − a₂T⁻¹ + a₃ ln T + a₄T + a₅T²/2 + a₆T³/3 + a₇T⁴/4 + b₂.
//! H at 298.15 K is the heat of formation (zero for elements), so enthalpies add up across
//! reactions. A condensed phase is its own species, valid over its range only.

use crate::elements::atomic_number;
use crate::formula::Formula;
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

/// The gas constant (J/(mol·K)), exact in the SI since 2019.
pub const R: f64 = 8.314_462_618;
/// The standard pressure of the data (Pa): 1 bar.
pub const STANDARD_PRESSURE: f64 = 1e5;

/// A species' phase.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
pub enum Phase {
    Gas,
    Liquid,
    Solid,
}

/// A chemical species.
#[derive(Clone, Debug, PartialEq)]
pub struct Species {
    /// Its name in the data (NASA's: `H2O`, `H2O(L)`, `Fe(a)`, `CaCO3(caL)`).
    pub name: String,
    pub formula: Formula,
    pub phase: Phase,
    /// Its molar mass (kg/mol).
    pub molar_mass: f64,
    /// Temperature range boundaries (K) and a polynomial for each range.
    ranges: Vec<f64>,
    polynomials: Vec<[f64; 9]>,
    /// Where its data come from.
    pub note: String,
    // Real-gas data (`real.ron` by name, or inline): `None` = ideal/no-liquid. Tc (K),
    // Pc (Pa), ω/polar, virial, Rackett; LJ σ in **Å** (metres rescales η by 10^-20).
    pub critical_t: Option<f64>,
    pub critical_p: Option<f64>,
    pub acentric: Option<f64>,
    pub polar_a: Option<f64>,
    pub polar_b: Option<f64>,
    pub virial: Option<bool>,
    pub rackett_z: Option<f64>,
    pub density_298: Option<f64>,
    pub lj_sigma_angstrom: Option<f64>,
    pub lj_epsilon_k: Option<f64>,
    pub steam_dilute: Option<(Vec<f64>, Vec<f64>)>,
    pub liquid_density_points: Option<Vec<(f64, f64)>>,
}

#[derive(Deserialize)]
struct SpeciesDef {
    name: String,
    atoms: Vec<(String, f64)>,
    phase: Phase,
    ranges: Vec<f64>,
    polynomials: Vec<Vec<f64>>,
    note: String,
    // Real-gas fields stated inline; `#[serde(default)]` only here (NASA rows state none).
    #[serde(default)]
    critical_t: Option<String>,
    #[serde(default)]
    critical_p: Option<String>,
    #[serde(default)]
    acentric: Option<f64>,
    #[serde(default)]
    polar_a: Option<f64>,
    #[serde(default)]
    polar_b: Option<f64>,
    #[serde(default)]
    virial: Option<bool>,
    #[serde(default)]
    rackett_z: Option<f64>,
    #[serde(default)]
    density_298: Option<f64>,
    #[serde(default)]
    lj_sigma_angstrom: Option<f64>,
    #[serde(default)]
    lj_epsilon_k: Option<f64>,
    #[serde(default)]
    steam_dilute: Option<(Vec<f64>, Vec<f64>)>,
    #[serde(default)]
    liquid_density_points: Option<Vec<(f64, f64)>>,
}

/// One `chemistry/real.ron` row (table `real`), merged by `name`; all else optional
/// (container `default`: a row with no `name` merges as `""` and is refused there).
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct RealDef {
    name: String,
    critical_t: Option<String>,
    critical_p: Option<String>,
    acentric: Option<f64>,
    polar_a: Option<f64>,
    polar_b: Option<f64>,
    virial: Option<bool>,
    rackett_z: Option<f64>,
    density_298: Option<f64>,
    lj_sigma_angstrom: Option<f64>,
    lj_epsilon_k: Option<f64>,
    steam_dilute: Option<(Vec<f64>, Vec<f64>)>,
    liquid_density_points: Option<Vec<(f64, f64)>>,
}

/// An optional temperature/pressure unit string as a plain SI number (K, Pa).
fn unit(n: &str, w: &str, s: &Option<String>, d: Dimension) -> Result<Option<f64>, String> {
    s.as_ref()
        .map(|v| parse_as(v, d).map_err(|e| format!("{n}: {w} {v:?}: {e}")))
        .transpose()
}
impl RealDef {
    /// Writes this row's whole statement onto `species`, checked by [`check_real`].
    fn apply(&self, s: &mut Species) -> Result<(), String> {
        const TEMP: Dimension = Dimension::TEMPERATURE;
        const PRES: Dimension = Dimension::PRESSURE;
        s.critical_t = unit(&self.name, "critical_t", &self.critical_t, TEMP)?;
        s.critical_p = unit(&self.name, "critical_p", &self.critical_p, PRES)?;
        (s.acentric, s.polar_a, s.polar_b, s.virial) =
            (self.acentric, self.polar_a, self.polar_b, self.virial);
        (s.rackett_z, s.density_298) = (self.rackett_z, self.density_298);
        (s.lj_sigma_angstrom, s.lj_epsilon_k) = (self.lj_sigma_angstrom, self.lj_epsilon_k);
        s.steam_dilute.clone_from(&self.steam_dilute);
        s.liquid_density_points
            .clone_from(&self.liquid_density_points);
        check_real(&s.name, s)
    }
}

/// Ranges/stated-together rules for real-gas data. # Errors: first broken rule.
fn check_real(name: &str, s: &Species) -> Result<(), String> {
    type Ranged<'a> = (&'a str, Option<f64>, fn(f64) -> bool);
    let ranged: [Ranged; 9] = [
        ("critical_t", s.critical_t, |x| x > 0.0 && x.is_finite()),
        ("critical_p", s.critical_p, |x| x > 0.0 && x.is_finite()),
        ("rackett_z", s.rackett_z, |x| x > 0.0 && x <= 1.0),
        ("density_298", s.density_298, |x| x >= 0.0 && x.is_finite()),
        ("lj_sigma_angstrom", s.lj_sigma_angstrom, |x| {
            x > 0.0 && x.is_finite()
        }),
        ("lj_epsilon_k", s.lj_epsilon_k, |x| x > 0.0 && x.is_finite()),
        ("acentric", s.acentric, f64::is_finite),
        ("polar_a", s.polar_a, f64::is_finite),
        ("polar_b", s.polar_b, f64::is_finite),
    ];
    if let Some((what, x, _)) = ranged.iter().find(|(_, v, f)| v.is_some_and(|x| !(*f)(x))) {
        return Err(format!("{name}: {what} {x:?} out of range"));
    }
    if s.lj_sigma_angstrom.is_some() != s.lj_epsilon_k.is_some() {
        return Err(format!("{name}: sigma/epsilon together or neither"));
    }
    if s.virial == Some(true)
        && (s.critical_t.is_none() || s.critical_p.is_none() || s.acentric.is_none())
    {
        return Err(format!("{name}: virial row needs Tc/Pc/omega"));
    }
    if let Some((h, l)) = &s.steam_dilute {
        if s.critical_t.is_none() {
            return Err(format!("{name}: steam_dilute needs critical_t"));
        }
        if h.is_empty() || l.is_empty() || h.iter().chain(l).any(|x| !x.is_finite()) {
            return Err(format!("{name}: steam_dilute coeffs non-empty, finite"));
        }
    }
    if let Some(points) = &s.liquid_density_points {
        let bad = points.is_empty()
            || points
                .iter()
                .any(|(t, d)| !(t.is_finite() && *d > 0.0 && d.is_finite()))
            || points.windows(2).any(|w| w[1].0 <= w[0].0);
        if bad {
            return Err(format!("{name}: density points rise in T, densities > 0"));
        }
    }
    Ok(())
}

impl Species {
    fn build(def: SpeciesDef) -> Result<Self, String> {
        let mut atoms = BTreeMap::new();
        for (symbol, n) in &def.atoms {
            let z =
                atomic_number(symbol).ok_or(format!("{}: unknown element {symbol}", def.name))?;
            *atoms.entry(z).or_insert(0.0) += n;
        }
        let ordered = def.ranges.windows(2).all(|w| w[0] < w[1]);
        if def.polynomials.is_empty() || def.ranges.len() != def.polynomials.len() + 1 || !ordered {
            return Err(format!("{}: ranges do not fit its polynomials", def.name));
        }
        let polynomials = (def.polynomials.iter())
            .map(|p| {
                <[f64; 9]>::try_from(p.as_slice())
                    .map_err(|_| format!("{}: a polynomial of {} coefficients", def.name, p.len()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let formula = Formula { atoms };
        let name = def.name.clone();
        let species = Self {
            critical_t: unit(&name, "critical_t", &def.critical_t, Dimension::TEMPERATURE)?,
            critical_p: unit(&name, "critical_p", &def.critical_p, Dimension::PRESSURE)?,
            acentric: def.acentric,
            polar_a: def.polar_a,
            polar_b: def.polar_b,
            virial: def.virial,
            rackett_z: def.rackett_z,
            density_298: def.density_298,
            lj_sigma_angstrom: def.lj_sigma_angstrom,
            lj_epsilon_k: def.lj_epsilon_k,
            steam_dilute: def.steam_dilute.clone(),
            liquid_density_points: def.liquid_density_points.clone(),
            molar_mass: formula.molar_mass(),
            name: def.name,
            formula,
            phase: def.phase,
            ranges: def.ranges,
            polynomials,
            note: def.note,
        };
        check_real(&name, &species)?;
        Ok(species)
    }

    pub fn range(&self) -> (f64, f64) {
        (self.ranges[0], self.ranges[self.ranges.len() - 1])
    }
    pub fn joins(&self) -> &[f64] {
        &self.ranges[1..self.ranges.len() - 1]
    }
    pub fn covers(&self, t: f64) -> bool {
        let (low, high) = self.range();
        (low..=high).contains(&t)
    }

    /// The polynomial for `t` (K): its range's, or the nearest end's beyond them.
    fn polynomial(&self, t: f64) -> &[f64; 9] {
        let k = self.ranges[1..self.ranges.len() - 1]
            .iter()
            .take_while(|&&b| t > b)
            .count();
        &self.polynomials[k]
    }

    /// c_p/R at `t` (K).
    pub fn cp_r(&self, t: f64) -> f64 {
        let a = self.polynomial(t);
        (a[0] / t + a[1]) / t + a[2] + t * (a[3] + t * (a[4] + t * (a[5] + t * a[6])))
    }

    /// H/RT at `t` (K).
    pub fn h_rt(&self, t: f64) -> f64 {
        let a = self.polynomial(t);
        let ln = creeer_math::det::ln(t);
        -a[0] / (t * t)
            + a[1] * ln / t
            + a[2]
            + t * (a[3] / 2.0 + t * (a[4] / 3.0 + t * (a[5] / 4.0 + t * a[6] / 5.0)))
            + a[7] / t
    }

    /// S/R at `t` (K), in the standard state.
    pub fn s_r(&self, t: f64) -> f64 {
        let a = self.polynomial(t);
        let ln = creeer_math::det::ln(t);
        -a[0] / (2.0 * t * t) - a[1] / t
            + a[2] * ln
            + t * (a[3] + t * (a[4] / 2.0 + t * (a[5] / 3.0 + t * a[6] / 4.0)))
            + a[8]
    }

    /// G/RT at `t` (K), in the standard state: H/RT − S/R.
    pub fn g_rt(&self, t: f64) -> f64 {
        self.h_rt(t) - self.s_r(t)
    }

    /// Molar heat capacity (J/(mol·K)), enthalpy (J/mol), entropy (J/(mol·K)) and Gibbs
    /// energy (J/mol) at `t` (K), standard state.
    pub fn cp(&self, t: f64) -> f64 {
        R * self.cp_r(t)
    }
    pub fn h(&self, t: f64) -> f64 {
        R * t * self.h_rt(t)
    }
    pub fn s(&self, t: f64) -> f64 {
        R * self.s_r(t)
    }
    pub fn g(&self, t: f64) -> f64 {
        R * t * self.g_rt(t)
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpeciesTable {
    species: Vec<Species>,
    index: HashMap<String, usize>,
}

/// The reference data shipped with the game.
const REFERENCE: &str = include_str!("../../../data/chemistry/species.ron");
const REAL_REFERENCE: &str = include_str!("../../../data/chemistry/real.ron");

impl SpeciesTable {
    /// Reads a species file.
    ///
    /// # Errors
    /// If it does not parse, a species is invalid, or a name repeats.
    pub fn parse(text: &str) -> Result<Self, String> {
        let defs: Vec<SpeciesDef> = ron::from_str(text).map_err(|e| format!("species: {e}"))?;
        Self::from_defs(defs)
    }

    /// Merges sidecar rows by name; unknown name is an error. # Errors: [`RealDef::apply`].
    fn merge_real(&mut self, rows: Vec<(RealDef, String)>) -> Result<(), String> {
        for (row, origin) in rows {
            let Some(&k) = self.index.get(&row.name) else {
                return Err(format!("{origin}: unknown real-gas species {:?}", row.name));
            };
            row.apply(&mut self.species[k])
                .map_err(|e| format!("{origin}: {e}"))?;
        }
        Ok(())
    }

    /// Species of all packs: table `species` (sidecar out) + `real`, by name. # Errors: merge/invalid.
    pub fn from_data(data: &creeer_data::Data) -> Result<Self, String> {
        use creeer_data::merge::Step;
        let mut species = data.table("species", "chemistry/*.ron");
        species.steps.retain(
            |step| !matches!(step, Step::File { path, .. } if *path == "chemistry/real.ron"),
        );
        let defs = species
            .merge_traced(creeer_data::merge::ron_list::<SpeciesDef>, |d| &d.name)
            .map_err(|e| e.to_string())?;
        let mut table = Self::default();
        for (def, origin) in defs {
            let built = Species::build(def).map_err(|e| format!("{origin}: {e}"))?;
            table.index.insert(built.name.clone(), table.species.len());
            table.species.push(built);
        }
        let rows = data
            .table("real", "chemistry/real.ron")
            .merge_traced(creeer_data::merge::ron_list::<RealDef>, |d| &d.name)
            .map_err(|e| e.to_string())?;
        table.merge_real(rows)?;
        Ok(table)
    }

    fn from_defs(defs: Vec<SpeciesDef>) -> Result<Self, String> {
        let mut table = Self::default();
        for def in defs {
            let species = Species::build(def)?;
            if table
                .index
                .insert(species.name.clone(), table.species.len())
                .is_some()
            {
                return Err(format!("species {} defined twice", species.name));
            }
            table.species.push(species);
        }
        Ok(table)
    }

    /// The species the game ships with.
    ///
    /// # Panics
    /// If the shipped data is broken (a test keeps it whole).
    pub fn reference() -> Self {
        let mut table = Self::parse(REFERENCE).expect("the shipped species parse");
        let rows: Vec<RealDef> = ron::from_str(REAL_REFERENCE).expect("sidecar parses");
        let rows = rows
            .into_iter()
            .map(|r| (r, "real.ron".to_owned()))
            .collect();
        table
            .merge_real(rows)
            .expect("sidecar fits the shipped species");
        table
    }

    pub fn get(&self, name: &str) -> Option<&Species> {
        self.index.get(name).map(|&k| &self.species[k])
    }
    pub fn index(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }
    pub fn all(&self) -> &[Species] {
        &self.species
    }
}
