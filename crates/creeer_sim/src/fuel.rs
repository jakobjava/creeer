//! Single fuel-lump chemistry (G3.2 step 2, research 5.2 rates 1-3, 5): one lump
//! dries, pyrolyses and oxidises against an explicit environment, ledgers closing
//! every step. No enclosure/gas lump/tick wiring here (steps 3+). Temperature is
//! matter state (LAWS 7) on the row's enthalpy curve, one node as `heat_state::Lump`;
//! syncs back through [`SolidHeat`]. Units kg, J, K, s, mol/m3. Material data from
//! the passed row (LAWS 2); code constants are universal chemistry (labelled) plus
//! two fitted pyrolysis process constants (rows carry no Arrhenius pair for it).

use crate::heat_state::SolidHeat;
use crate::solid::SolidBody;
use creeer_chem::shrinking::Particle;
use creeer_materials::Material;
use creeer_materials::elements::atomic_weight;
use creeer_materials::reaction::{Elements, Reaction, Volatiles};
use creeer_materials::species::R;
use creeer_math::det;
use creeer_thermal::Enthalpy;
use std::sync::Arc;

/// Global pyrolysis rate `k = A exp(-Ea/RT)` (1/s) on the virgin dry mass:
/// fitted process constants, labelled as such (the rows carry onset and
/// yield, no Arrhenius pair). Ea = 180 kJ/mol sits in the global wood
/// decomposition band (Di Blasi 2008: single-step fits run roughly
/// 150-250 kJ/mol by component); A is set so k(773 K) = 0.02/s, a small
/// lump held at 500 degC pyrolysing with a ~50 s time constant, and the pair
/// then puts k(553 K, the FAO onset) near 3e-7/s — onset is an emergent
/// cliff, the row gate below only forbids rates under it outright.
const PYROLYSIS_A: f64 = 2.9e10;
const PYROLYSIS_EA: f64 = 180_000.0;
/// Water vaporisation (J/kg) and liquid specific heat (J/(kg K)): universal
/// constants of water (IAPWS values, as the ice row carries), not fitted
/// game data. 2.44 MJ/kg is the research's evaporation cost at room
/// temperature (Appendix B.1), so sensible heating to boiling is added on
/// top of it only below 373.15 K, never double-counted past it.
const LATENT_WATER: f64 = 2.44e6;
const WATER_CP: f64 = 4181.0;
const BOIL_K: f64 = 373.15;
/// Heat released by C(gr) + O2 -> CO2 (J/mol C): the standard formation
/// enthalpy of CO2, universal chemistry (char is carbon, research Q4).
const CARBON_OXIDATION_J_PER_MOL: f64 = 393_522.0;

/// The explicit environment one step trades against (no enclosure guessing:
/// step 3's gas lump will state these from ports and draft).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuelEnvironment {
    /// Bath/surroundings temperature (K) the conductance leads to.
    pub bath_k: f64,
    /// Lump-to-bath conductance (W/K): the caller's heat-transfer link
    /// (a thermal-network conductance, a jet correlation, a test rig).
    pub conductance_w_per_k: f64,
    /// Imposed net heat power into the lump (W, signed): heat flux times
    /// exposed area, stated by the caller (0 when the bath link carries it).
    pub imposed_heat_w: f64,
    /// Oxygen concentration at the lump surface (mol/m3): 0 is an inert
    /// bath (pyrolysis without oxidation); a stream holds it constant.
    pub oxygen_conc_mol_m3: f64,
    /// Gas-film mass-transfer coefficient (m/s) for the shrinking core;
    /// `f64::INFINITY` means no film resistance (a stated stream limit).
    pub film_m_s: f64,
}

impl FuelEnvironment {
    /// A still bath at `bath_k` through `conductance_w_per_k`, inert.
    pub fn inert_bath(bath_k: f64, conductance_w_per_k: f64) -> Self {
        Self {
            bath_k,
            conductance_w_per_k,
            imposed_heat_w: 0.0,
            oxygen_conc_mol_m3: 0.0,
            film_m_s: f64::INFINITY,
        }
    }

    /// Constant imposed heat power (W) with no bath link, at the stated
    /// oxygen concentration and film coefficient.
    pub fn imposed(power_w: f64, oxygen_conc_mol_m3: f64, film_m_s: f64) -> Self {
        Self {
            bath_k: 293.15,
            conductance_w_per_k: 0.0,
            imposed_heat_w: power_w,
            oxygen_conc_mol_m3,
            film_m_s,
        }
    }
}

/// What left (and what heat moved) in one step. Element masses close by
/// construction: volatiles carry exactly the consumed virgin's elements
/// less what stayed as char (pure C) and ash — the row's proxy species
/// fractions are a rounded fit (validator band 0.01 kg/kg), far too coarse
/// for a 1e-9 ledger, so `volatile_species` reports them as the reference
/// split of the primary volatile mass for step 3's gas lump while
/// `volatile_elements` is the exact book.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepOutput {
    /// Steam leaving (kg water).
    pub water_kg: f64,
    /// Latent heat the drying charged the lump (J, removed).
    pub latent_heat_j: f64,
    /// Virgin dry wood consumed by pyrolysis (kg).
    pub dry_pyrolysed_kg: f64,
    /// Volatile elements leaving (kg per element; ash stays, so 0 there).
    /// Includes any secondary char loss when the peak temperature rose.
    pub volatile_elements: Elements,
    /// Proxy species split of the primary volatile mass (kg each, by row).
    pub volatile_species: Volatiles,
    /// Net char change (kg): production less secondary loss less oxidation.
    pub char_delta_kg: f64,
    /// Ash added to the residue (kg).
    pub ash_delta_kg: f64,
    /// Char carbon oxidised (kg C) and the CO2/O2 it made/consumed (kg).
    pub carbon_oxidised_kg: f64,
    pub co2_kg: f64,
    pub oxygen_consumed_kg: f64,
    /// Heat into the lump from pyrolysis (J, signed by the row: the row's
    /// heat of pyrolysis is positive when it absorbs, so this is its
    /// negative times the dry mass consumed).
    pub pyrolysis_heat_j: f64,
    /// Heat into the lump from char oxidation (J, >= 0).
    pub oxidation_heat_j: f64,
    /// External heat into the lump this step: bath link plus imposed (J).
    pub external_heat_j: f64,
    /// Sensible enthalpy carried out by solid-origin departing mass (steam,
    /// volatiles, oxidised carbon) at the enthalpy it had when it left (J).
    /// The step's sensible ledger is:
    /// dH = external + pyrolysis + oxidation - latent - departing.
    pub departing_sensible_j: f64,
    /// Lump temperature after the step (K).
    pub temperature_k: f64,
    /// Peak temperature reached, for the yield severity (K).
    pub peak_k: f64,
}

impl Default for StepOutput {
    fn default() -> Self {
        Self {
            water_kg: 0.0,
            latent_heat_j: 0.0,
            dry_pyrolysed_kg: 0.0,
            volatile_elements: Elements {
                carbon: 0.0,
                hydrogen: 0.0,
                oxygen: 0.0,
                nitrogen: 0.0,
                ash: 0.0,
            },
            volatile_species: Volatiles {
                co: 0.0,
                co2: 0.0,
                h2o: 0.0,
                h2: 0.0,
                ch4: 0.0,
                n2: 0.0,
            },
            char_delta_kg: 0.0,
            ash_delta_kg: 0.0,
            carbon_oxidised_kg: 0.0,
            co2_kg: 0.0,
            oxygen_consumed_kg: 0.0,
            pyrolysis_heat_j: 0.0,
            oxidation_heat_j: 0.0,
            external_heat_j: 0.0,
            departing_sensible_j: 0.0,
            temperature_k: 0.0,
            peak_k: 0.0,
        }
    }
}

impl StepOutput {
    /// Net reaction heat into the lump (J): pyrolysis plus oxidation.
    pub fn reaction_heat_j(&self) -> f64 {
        self.pyrolysis_heat_j + self.oxidation_heat_j
    }
}

/// One fuel lump: virgin dry wood, water, char and ash masses, its sensible
/// enthalpy in the row's enthalpy curve, and the bookkeeping the rates need
/// (severity peak, converted dry mass, char-particle reference). Built from
/// a mass and a [`SolidHeat`] (the state on a solid), stepped against a
/// passed reaction row and an explicit [`FuelEnvironment`].
#[derive(Clone, Debug)]
pub struct FuelLump {
    virgin_kg: f64,
    water_kg: f64,
    char_kg: f64,
    ash_kg: f64,
    /// Sensible enthalpy (J from 20 degC) on the row curve; temperature
    /// follows by inversion, so every joule booked lands exactly.
    heat_j: f64,
    temp_k: f64,
    peak_k: f64,
    /// Virgin dry mass consumed since construction (kg), for the yield
    /// telescoping: char from pyrolysis tracks converted * y(peak).
    converted_kg: f64,
    /// Net char produced by pyrolysis so far (kg, after secondary losses,
    /// before oxidation deductions).
    pyro_produced_kg: f64,
    /// Of the oxidised char, how much was pyrolysis-born (kg).
    pyro_oxidised_kg: f64,
    /// Char inventory the oxidation conversion refers to: born char plus
    /// pyrolysis production less secondary loss (kg). Present char plus
    /// oxidised char always equals it.
    char_ref_kg: f64,
    /// Equivalent outer radius (m) of the char particle (geometry input:
    /// step 3 derives it from the solid's cells; here it is stated).
    radius_m: f64,
    enthalpy: Arc<Enthalpy>,
    /// Curve specific enthalpies at the retarget guard bounds
    /// (`step.rs` RETARGET_T_MIN/MAX_K), cached at birth.
    h_lo_j_kg: f64,
    h_hi_j_kg: f64,
}

fn carbon_molar_kg() -> f64 {
    atomic_weight(6) * 1e-3
}

fn sphere_volume(radius_m: f64) -> f64 {
    4.0 / 3.0 * std::f64::consts::PI * radius_m * radius_m * radius_m
}

/// Equivalent sphere radius (m) of `mass_kg` at `density` (kg/m3).
pub fn equiv_radius(mass_kg: f64, density: f64) -> f64 {
    det::cbrt(3.0 * mass_kg / density / (4.0 * std::f64::consts::PI))
}

/// The surface-reaction velocity (m/s) of a row at `temp_k`:
/// `a * T^beta * exp(-Ea/(R T))`, the kinetics form of `creeer_chem`.
pub fn oxidation_surface(reaction: &Reaction, temp_k: f64) -> f64 {
    reaction.oxidation_a
        * det::pow(temp_k, reaction.oxidation_beta)
        * det::exp(-reaction.oxidation_activation / (R * temp_k))
}
impl FuelLump {
    /// A lump of `mass_kg` in heat state `heat` of `material`, char
    /// particle radius `radius_m`. Partitions the mass as the state reads
    /// (research 5.2 state): dry = mass/(1+moisture), char = dry *
    /// charred fraction, virgin = the rest of the dry fuel (its ash is
    /// still inside it; separated ash starts at zero and grows only as
    /// pyrolysis consumes virgin). Charred 1.0 is a fully charred lump.
    pub fn new(mass_kg: f64, heat: &SolidHeat, material: &Material, radius_m: f64) -> Self {
        assert!(
            material.reaction.is_some(),
            "a fuel lump needs a reaction row"
        );
        assert!(mass_kg > 0.0 && heat.valid(), "a fuel lump needs matter");
        assert!(radius_m > 0.0, "a fuel lump needs a radius");
        let dry = mass_kg / (1.0 + heat.moisture_dry);
        let water = mass_kg - dry;
        let char = dry * heat.charred;
        let virgin = dry - char;
        let ash = 0.0;
        // One node: collapse any surface/core gradient by enthalpy, the
        // heat_state policy, so the lump is born holding exactly the
        // solid's mass-weighted enthalpy.
        let temp_k = heat.enthalpy_mean_k(material);
        let enthalpy = Arc::new(Enthalpy::new(&material.specific_heat, material.melting));
        let heat_j = mass_kg * enthalpy.at(temp_k);
        let h_lo_j_kg = enthalpy.at(step::RETARGET_T_MIN_K);
        let h_hi_j_kg = enthalpy.at(step::RETARGET_T_MAX_K);
        Self {
            virgin_kg: virgin,
            water_kg: water,
            char_kg: char,
            ash_kg: ash,
            heat_j,
            temp_k,
            peak_k: temp_k,
            converted_kg: 0.0,
            pyro_produced_kg: 0.0,
            pyro_oxidised_kg: 0.0,
            char_ref_kg: char,
            radius_m,
            enthalpy,
            h_lo_j_kg,
            h_hi_j_kg,
        }
    }

    /// The lump of `solid` (its mass and heat state) at particle
    /// `radius_m`, in its material row.
    pub fn from_solid(solid: &SolidBody, material: &Material, radius_m: f64) -> Self {
        Self::new(solid.mass(), &solid.heat, material, radius_m)
    }

    /// Total solid mass now (kg): water + virgin + char + ash.
    pub fn mass_kg(&self) -> f64 {
        self.water_kg + self.virgin_kg + self.char_kg + self.ash_kg
    }

    /// Dry matter now (kg): virgin + char + ash (the moisture basis).
    pub fn dry_kg(&self) -> f64 {
        self.virgin_kg + self.char_kg + self.ash_kg
    }

    pub fn water_kg(&self) -> f64 {
        self.water_kg
    }

    pub fn virgin_kg(&self) -> f64 {
        self.virgin_kg
    }

    pub fn char_kg(&self) -> f64 {
        self.char_kg
    }

    pub fn ash_kg(&self) -> f64 {
        self.ash_kg
    }

    /// Lump temperature (K), the enthalpy-mean single node.
    pub fn temperature_k(&self) -> f64 {
        self.temp_k
    }

    /// Peak temperature reached (K): the yield severity.
    pub fn peak_k(&self) -> f64 {
        self.peak_k
    }

    /// Sensible enthalpy held (J from 20 degC, on the row curve).
    pub fn sensible_joules(&self) -> f64 {
        self.heat_j
    }

    /// Char oxidation conversion: oxidised carbon over the char inventory
    /// it refers to (0 with no char).
    pub fn char_conversion(&self) -> f64 {
        if self.char_ref_kg > 0.0 {
            ((self.char_ref_kg - self.char_kg) / self.char_ref_kg).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The lump's state as a [`SolidHeat`]: both temperatures at the single
    /// node, moisture on the dry basis now, charred over the dry matter now.
    pub fn heat_state(&self) -> SolidHeat {
        let dry = self.dry_kg();
        SolidHeat {
            surface_k: self.temp_k,
            core_k: self.temp_k,
            moisture_dry: if dry > 0.0 { self.water_kg / dry } else { 0.0 },
            charred: if dry > 0.0 {
                (self.char_kg / dry).clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }

    /// Writes the lump's state back onto a solid (one-node temperatures,
    /// fractions by mass as [`heat_state`](Self::heat_state) states).
    pub fn sync_into(&self, solid: &mut SolidBody) {
        solid.heat = self.heat_state();
    }

    /// Carbon molar density of the char particle (mol/m3) *now*: the char
    /// inventory (`char_ref_kg`) over the particle volume, computed per call
    /// and never frozen at first formation (fix round 1; a born-char lump's
    /// inventory is constant under oxidation, so its density is unchanged).
    fn molar_density_now(&self) -> f64 {
        if self.char_ref_kg > 0.0 {
            (self.char_ref_kg / carbon_molar_kg()) / sphere_volume(self.radius_m)
        } else {
            0.0
        }
    }

    /// The shrinking-core particle of this lump's char under `reaction` at
    /// `temp_k` with gas film `film_m_s`: surface velocity from the row's
    /// Arrhenius triple, product-layer diffusivity the row's ash value,
    /// one mole of carbon per mole of oxygen (b = 1), molar density as
    /// [`molar_density_now`](Self::molar_density_now). The adapter over
    /// `creeer_chem::shrinking::Particle` (sim-side; chem is reused, not
    /// edited).
    ///
    /// # Panics
    /// If the lump has no char inventory: a zero-density particle would convert
    /// to 1.0 from nothing in chem's closed form, so the adapter refuses.
    pub fn oxidation_particle(&self, reaction: &Reaction, temp_k: f64, film_m_s: f64) -> Particle {
        assert!(
            self.char_ref_kg > 0.0,
            "no char to oxidise: oxidation_particle needs a char inventory"
        );
        Particle {
            radius: self.radius_m,
            density: self.molar_density_now(),
            b: 1.0,
            film: film_m_s,
            diffusivity: reaction.ash_diffusivity,
            surface: oxidation_surface(reaction, temp_k),
        }
    }
}

mod step;
