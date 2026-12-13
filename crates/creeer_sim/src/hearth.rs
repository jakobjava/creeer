//! Hearth gas lump (G3.2 step 3, research section 5.3/5.5): one well-mixed
//! gas parcel per volume trading with one or more fuel lumps through stated
//! ports and thermal links. Air flows in, oxygen is depleted by the bed,
//! steam/volatiles/CO2 feed the gas, the parcel reacts, and exhaust plus
//! radiation/wall losses leave as booked joules. The temperature-vs-airflow
//! curve is meant to emerge from this balance, never from a coded curve.
//!
//! No registry, tick caller or play scene here (steps 4+): the caller states
//! the lumps, the port flow and every loss link. Units: mol, J, K, s, Pa, m3.

use crate::fuel::FuelLump;
use creeer_chem::System;
use creeer_materials::reaction::Reaction;
use creeer_materials::species::{R, SpeciesTable};

/// The gas species subset (research 5.1/5.3), gases first as `System` keeps
/// them, then the one condensed phase graphite whose Boudouard deposition the
/// equilibrium may form. `CH4` stands for the volatile hydrocarbon proxy.
pub const HEARTH_SPECIES: [&str; 8] = ["O2", "N2", "CO", "CO2", "H2O", "H2", "CH4", "C(gr)"];

/// Stefan-Boltzmann constant (W/(m2 K4)), the exact SI value (research 2.7).
pub const STEFAN_BOLTZMANN: f64 = 5.670_374_419e-8;

/// Which gas-chemistry method a step used (the step-3 spike, research 5.3).
/// The `Hearth::step` interface (rates in, joules booked) is identical for
/// both; only the parcel reaction inside differs. Temporary spike surface:
/// the loser is deleted once the ADR records the choice (LAWS 12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GasMethod {
    /// `equilibrate(Fixed::Hp)` on the assembled parcel (research 5.3).
    Parcel,
    /// `creeer_chem::Reactor` (BDF2, constant pressure) on the same parcels.
    Reactor,
}

/// A port: an opening of stated area and discharge coefficient (research
/// 5.5). Step 4 measures areas from geometry; here they are rig inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Port {
    pub area_m2: f64,
    /// Discharge coefficient Cd (sharp hole ~0.6, research 5.5/B.4).
    pub discharge_coeff: f64,
}

/// The orifice law (research 5.5): `Q = Cd A sign(dp) sqrt(2|dp|/rho)` in
/// m3/s, `dp` the pressure difference driving flow from the high side (Pa),
/// `rho` the density on the upstream side (kg/m3).
pub fn orifice_flow_m3_s(port: &Port, dp_pa: f64, rho_kg_m3: f64) -> f64 {
    assert!(
        port.area_m2 >= 0.0 && port.discharge_coeff >= 0.0 && rho_kg_m3 > 0.0,
        "a port needs an area, a coefficient and a density"
    );
    port.discharge_coeff
        * port.area_m2
        * dp_pa.signum()
        * (2.0 * dp_pa.abs() / rho_kg_m3).sqrt()
}

/// One well-mixed gas parcel (research 5.3): moles of the hearth species
/// subset (aligned with the owning hearth's `System`), its temperature, and
/// the open-volume pressure (ambient plus a stated draft only; a hearth is
/// never a sealed vessel, research 5.1). Volume is stated for the initial
/// inventory; the parcel breathes at constant pressure thereafter.
#[derive(Clone, Debug)]
pub struct GasLump {
    pub moles: Vec<f64>,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub volume_m3: f64,
}

impl GasLump {
    /// Total gas moles (condensed graphite excluded: it holds no pressure).
    pub fn gas_moles(&self, sys: &System) -> f64 {
        self.moles[..sys.gases].iter().sum()
    }

    /// Mole fraction of species index `j` in the gas phase (0 if empty).
    pub fn mole_fraction(&self, sys: &System, j: usize) -> f64 {
        let total = self.gas_moles(sys);
        if total > 0.0 && j < sys.gases {
            self.moles[j] / total
        } else {
            0.0
        }
    }

    /// Carbon moles held (every carbon-bearing species, graphite included),
    /// for the carbon ledger.
    pub fn carbon_moles(&self, sys: &System) -> f64 {
        carbon_moles(sys, &self.moles)
    }
}

/// Carbon moles in a mole vector of `sys` (the carbon row of `atoms`).
pub fn carbon_moles(sys: &System, moles: &[f64]) -> f64 {
    let Some(row) = sys.elements.iter().position(|&z| z == 6) else {
        return 0.0;
    };
    sys.atoms[row]
        .iter()
        .zip(moles)
        .map(|(a, n)| a * n)
        .sum()
}

/// Stated rig inputs for one hearth (research 5.1/5.3/5.5): every number a
/// caller must state, with its source in the test that pins it. Nothing here
/// is a fitted curve constant; step 4 derives open-area terms from geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HearthConfig {
    /// Gas volume holding the initial inventory (m3).
    pub volume_m3: f64,
    /// Ambient temperature (K) of inflow air and surroundings.
    pub ambient_k: f64,
    /// Ambient pressure (Pa); the lump breathes at this pressure.
    pub pressure_pa: f64,
    /// Oxygen mole fraction of inflow air; the rest is N2 (argon lumped
    /// into N2, research 5.3).
    pub oxygen_mole_fraction: f64,
    /// Bed cross-section normal to the through-flow (m2), for the
    /// superficial gas velocity behind the film correlation.
    pub bed_cross_section_m2: f64,
    /// Exposed bed area radiating to the surroundings (m2): the heap's
    /// upper surface; interior lumps see each other (cavity, research 5.4).
    pub exposed_radiation_area_m2: f64,
    /// Gas-to-ambient wall conductance (W/K): conduction through the hood
    /// walls (k A / L with stated k, A, L folded into this one link).
    pub wall_conductance_w_per_k: f64,
}

/// One fuel lump in the hearth, with the char-particle radius its oxidation
/// was built at (the lump carries it internally too; the hearth needs it for
/// film and convection areas, so the rig states it once here).
pub struct HearthLump {
    pub lump: FuelLump,
    pub radius_m: f64,
}

/// One hearth step's book (research 5.3's interface: rates in, joules booked,
/// with the method hidden). Every joule that moved is a named field; the
/// step's energy ledger is
/// `dH_solid + dH_gas = air_enthalpy - exhaust_enthalpy - radiation
/// - wall_loss + transfer_correction`
/// where the correction is the enthalpy-basis difference between the solid
/// row curve (sensible only, reaction heats lumped in) and the chem species
/// enthalpies (formation included) for the species that crossed — computed
/// from both sides independently in `step`, never as a ledger residual.
#[derive(Clone, Debug, PartialEq)]
pub struct HearthOutput {
    /// Lump temperatures after the step (K, lump order).
    pub bed_temperatures_k: Vec<f64>,
    /// Mean lump temperature (K).
    pub bed_temperature_k: f64,
    /// Gas temperature after the step (K).
    pub gas_temperature_k: f64,
    /// Exhaust parcel this step (mol): total, CO2, CO and their carbon.
    pub exhaust_total_mol: f64,
    pub exhaust_co2_mol: f64,
    pub exhaust_co_mol: f64,
    pub exhaust_carbon_mol: f64,
    /// Air parcel in this step (mol, at ambient conditions).
    pub air_in_mol: f64,
    /// Fuel booking into the gas this step (mol): char oxidised to CO2,
    /// steam made, proxy volatiles fed.
    pub oxidised_carbon_mol: f64,
    pub steam_mol: f64,
    pub volatile_mol: f64,
    /// Smoke proxy rate (mol/s): exhaust parcel plus its unburned fuel
    /// fraction (CO + CH4 + H2 in the exhaust parcel), research 5.3.
    pub smoke_proxy_mol_s: f64,
    /// Booked joules this step: bed radiation out, gas wall loss out, air
    /// enthalpy in, exhaust enthalpy out, bed<->gas bath transfer (into
    /// the solids, internal), and the transfer-basis correction.
    pub radiation_j: f64,
    pub wall_loss_j: f64,
    pub air_enthalpy_j: f64,
    pub exhaust_enthalpy_j: f64,
    pub bath_transfer_j: f64,
    pub transfer_correction_j: f64,
}

/// The hearth: one gas lump, its fuel lumps, and the stated config. The gas
/// chemistry method is a spike switch (see `GasMethod`); `step` books joules
/// identically either way.
pub struct Hearth {
    pub cfg: HearthConfig,
    pub sys: System,
    pub gas: GasLump,
    pub lumps: Vec<HearthLump>,
    pub reaction: Reaction,
    pub emissivity: f64,
    pub method: GasMethod,
    idx_o2: usize,
    idx_n2: usize,
    idx_co: usize,
    idx_co2: usize,
    idx_h2o: usize,
    idx_h2: usize,
    idx_ch4: usize,
    warm: Option<(Vec<f64>, f64)>,
    spike_reactor: Option<creeer_chem::reactor::Reactor>,
}

impl Hearth {
    /// A hearth of `lumps` (one material bed: `reaction` is that material's
    /// row, `emissivity` its row value) over the gas `cfg` states. The gas
    /// starts as still air at ambient filling `cfg.volume_m3`.
    pub fn new(
        cfg: HearthConfig,
        lumps: Vec<HearthLump>,
        reaction: Reaction,
        emissivity: f64,
    ) -> Self {
        assert!(
            cfg.volume_m3 > 0.0
                && cfg.ambient_k > 0.0
                && cfg.pressure_pa > 0.0
                && (0.0..=1.0).contains(&cfg.oxygen_mole_fraction)
                && cfg.bed_cross_section_m2 > 0.0
                && cfg.exposed_radiation_area_m2 > 0.0
                && cfg.wall_conductance_w_per_k >= 0.0
                && !lumps.is_empty(),
            "a hearth needs a volume, an ambient, a bed and stated links"
        );
        let sys = System::new(&SpeciesTable::reference(), &HEARTH_SPECIES)
            .expect("the hearth species subset is in the table");
        let idx = |name: &str| sys.index(name).expect("subset species");
        let (i_o2, i_n2, i_co, i_co2, i_h2o, i_h2, i_ch4) = (
            idx("O2"),
            idx("N2"),
            idx("CO"),
            idx("CO2"),
            idx("H2O"),
            idx("H2"),
            idx("CH4"),
        );
        let mut moles = vec![0.0; sys.species.len()];
        let total = cfg.pressure_pa * cfg.volume_m3 / (R * cfg.ambient_k);
        moles[i_o2] = total * cfg.oxygen_mole_fraction;
        moles[i_n2] = total * (1.0 - cfg.oxygen_mole_fraction);
        Self {
            gas: GasLump {
                moles,
                temperature_k: cfg.ambient_k,
                pressure_pa: cfg.pressure_pa,
                volume_m3: cfg.volume_m3,
            },
            cfg,
            sys,
            lumps,
            reaction,
            emissivity,
            method: GasMethod::Parcel,
            idx_o2: i_o2,
            idx_n2: i_n2,
            idx_co: i_co,
            idx_co2: i_co2,
            idx_h2o: i_h2o,
            idx_h2: i_h2,
            idx_ch4: i_ch4,
            warm: None,
            spike_reactor: None,
        }
    }

    /// Species indices a step needs (subset order of `HEARTH_SPECIES`).
    pub(crate) fn indices(&self) -> (usize, usize, usize, usize, usize, usize, usize) {
        (
            self.idx_o2,
            self.idx_n2,
            self.idx_co,
            self.idx_co2,
            self.idx_h2o,
            self.idx_h2,
            self.idx_ch4,
        )
    }

    /// Mean temperature of the fuel lumps now (K).
    pub fn bed_temperature_k(&self) -> f64 {
        let n = self.lumps.len() as f64;
        self.lumps.iter().map(|h| h.lump.temperature_k()).sum::<f64>() / n
    }

    /// Char carbon held in the solids now (mol of carbon; born char is
    /// booked as pure carbon, virgin carbon by the row composition).
    pub fn solid_carbon_mol(&self) -> f64 {
        let m_c = creeer_materials::elements::atomic_weight(6) * 1e-3;
        self.lumps
            .iter()
            .map(|h| {
                (h.lump.char_kg() + h.lump.virgin_kg() * self.reaction.elements.carbon) / m_c
            })
            .sum()
    }

    /// Sensible enthalpy held in the solids now (J, row curves).
    pub fn solid_sensible_j(&self) -> f64 {
        self.lumps.iter().map(|h| h.lump.sensible_joules()).sum()
    }

    /// Gas enthalpy now (J, chem curve from the elements at 298.15 K).
    pub fn gas_enthalpy_j(&self) -> f64 {
        self.sys
            .enthalpy(&self.gas.moles, self.gas.temperature_k)
    }
}

mod step;
