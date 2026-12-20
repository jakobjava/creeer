//! Hearth gas lump (G3.2 step 3, research 5.3/5.5): one well-mixed gas parcel per volume
//! trading with fuel lumps through stated ports and thermal links — air in, oxygen
//! depleted by the bed, steam/volatiles/CO2 in, exhaust and losses booked out. The
//! temperature-vs-airflow curve emerges from this balance, never a coded curve. No
//! registry, tick caller or play scene here (steps 4+): the caller states lumps, port
//! flow and loss links. Units: mol, J, K, s, Pa, m3.

use crate::fuel::FuelLump;
use creeer_chem::System;
use creeer_materials::reaction::Reaction;
use creeer_materials::species::R;

/// The gas species subset (research 5.1/5.3), gases first as `System` keeps
/// them, then the one condensed phase graphite whose Boudouard deposition the
/// equilibrium may form. `CH4` stands for the volatile hydrocarbon proxy.
pub const HEARTH_SPECIES: [&str; 8] = ["O2", "N2", "CO", "CO2", "H2O", "H2", "CH4", "C(gr)"];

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
    port.discharge_coeff * port.area_m2 * dp_pa.signum() * (2.0 * dp_pa.abs() / rho_kg_m3).sqrt()
}

/// Natural-draft loop flow (m3/s) through an inlet and an outlet orifice
/// in series under a buoyancy pressure `draft_pa` (Pa, research 5.5):
/// the draft is spent across both restrictions,
/// `dp = (rho_in / (Cd_in A_in)^2 + rho_out / (Cd_out A_out)^2) Q^2 / 2`.
/// Densities are the upstream values on each side (ambient air in, hot
/// gas out). No loop when the draft or either effective area is zero.
pub fn series_port_flow_m3_s(
    inlet: &Port,
    outlet: &Port,
    draft_pa: f64,
    rho_in_kg_m3: f64,
    rho_out_kg_m3: f64,
) -> f64 {
    let eff_in = inlet.discharge_coeff * inlet.area_m2;
    let eff_out = outlet.discharge_coeff * outlet.area_m2;
    if draft_pa <= 0.0 || eff_in <= 0.0 || eff_out <= 0.0 {
        return 0.0;
    }
    let denom = rho_in_kg_m3 / (eff_in * eff_in) + rho_out_kg_m3 / (eff_out * eff_out);
    (2.0 * draft_pa / denom).sqrt()
}

/// One well-mixed gas parcel (research 5.3): moles of the hearth species
/// subset (aligned with the owning hearth's `System`), its temperature, and
/// the open-volume pressure (ambient plus a stated draft only; a hearth is
/// never a sealed vessel, research 5.1). Volume is stated for the initial
/// inventory and recomputed from `n R T / p` after every step as the
/// parcel breathes at constant pressure (step-4 minor 5).
#[derive(Clone, Debug, PartialEq)]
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
    sys.atoms[row].iter().zip(moles).map(|(a, n)| a * n).sum()
}

/// Oxygen atoms (mol of O atoms) in a mole vector of `sys` (the oxygen
/// row of `atoms`), for the oxygen ledger (step-4 minor 3).
pub fn oxygen_moles(sys: &System, moles: &[f64]) -> f64 {
    let Some(row) = sys.elements.iter().position(|&z| z == 8) else {
        return 0.0;
    };
    sys.atoms[row].iter().zip(moles).map(|(a, n)| a * n).sum()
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
    /// Gas-to-ambient wall conductance (W/K): conduction through the hood
    /// walls (k A / L with stated k, A, L folded into this one link).
    pub wall_conductance_w_per_k: f64,
}

/// One fuel lump in the hearth, with the char-particle radius its oxidation
/// was built at (the lump carries it internally too; the hearth needs it for
/// film and convection areas, so the rig states it once here).
#[derive(Debug)]
pub struct HearthLump {
    pub lump: FuelLump,
    pub radius_m: f64,
    /// Surface area of this lump radiating to the surroundings (m2): its
    /// uncovered (or otherwise exposed) area — step 4's registry measures
    /// it per lump from cover geometry (research 5.4 cavity links);
    /// interior lumps see each other, so covered area radiates ~0 here.
    pub radiation_area_m2: f64,
    /// Local through-flow velocity at this lump as a multiple of the bed
    /// superficial velocity (dimensionless, >= 0): 1.0 is the uniform-bed
    /// rig; step 4's registry scales it by each lump's inlet spreading
    /// geometry (research 5.4 local gas velocity).
    pub velocity_scale: f64,
}

/// One hearth step's book (research 5.3): every joule that moved is a
/// named field; the energy ledger is `dH_solid + dH_gas = air -
/// exhaust - radiation - wall + correction`, the correction computed
/// from both sides independently in `step`, never as a residual.
#[derive(Clone, Debug, PartialEq)]
pub struct HearthOutput {
    /// Lump temperatures after the step (K, lump order).
    pub bed_temperatures_k: Vec<f64>,
    /// Mean lump temperature (K).
    pub bed_temperature_k: f64,
    /// Gas temperature after the step (K).
    pub gas_temperature_k: f64,
    /// Exhaust parcel this step (mol): total, CO2, CO, their carbon and
    /// the parcel's oxygen atoms (mol of O atoms, for the O ledger).
    pub exhaust_total_mol: f64,
    pub exhaust_co2_mol: f64,
    pub exhaust_co_mol: f64,
    pub exhaust_carbon_mol: f64,
    pub exhaust_oxygen_mol: f64,
    /// Air parcel in this step (mol, at ambient conditions).
    pub air_in_mol: f64,
    /// Fuel booking into the gas this step (mol): oxidised char carbon
    /// (CO2 up to held O2, then CO, then graphite), steam, volatiles
    /// (exact-element booking). Boudouard-gasified carbon is booked
    /// separately in `gasified_carbon_mol`; the two sum to reaction
    /// carbon lost by the solids.
    pub oxidised_carbon_mol: f64,
    /// Char carbon gasified by CO2 this step (mol C, step 3b).
    pub gasified_carbon_mol: f64,
    pub steam_mol: f64,
    pub volatile_mol: f64,
    /// Volatile elements booked into the gas this step (kg of
    /// C+H+O+N leaving the solids; the mass-ledger companion of
    /// `volatile_mol`, round-1 blocker fix).
    pub volatile_elements_kg: f64,
    /// Ash mass retired from spent lumps into the hearth ash sink
    /// this step (kg; see `Hearth::ash_kg`).
    pub ash_retired_kg: f64,
    /// Volatile burn rate (mol/s): moles fed this step, consumed by the
    /// parcel equilibrium (research 5.3; remainders count in the smoke
    /// proxy). Flame presentation rides on this rate (research 5.7).
    pub volatile_burn_mol_s: f64,
    /// Smoke proxy rate (mol/s): exhaust parcel plus its unburned fuel
    /// fraction (CO + CH4 + H2 in the exhaust parcel), research 5.3.
    pub smoke_proxy_mol_s: f64,
    /// Booked joules this step: radiation/wall out, air in, exhaust
    /// out, bath transfer (internal), transfer-basis correction.
    pub radiation_j: f64,
    pub wall_loss_j: f64,
    pub air_enthalpy_j: f64,
    pub exhaust_enthalpy_j: f64,
    pub bath_transfer_j: f64,
    pub transfer_correction_j: f64,
    /// Per-layer gas temperatures after the step (K, path order;
    /// one entry, the parcel temperature, for the 1-layer case).
    pub layer_gas_temperatures_k: Vec<f64>,
    /// Per-layer CO mole fractions after the step (path order).
    pub layer_co_mole_fraction: Vec<f64>,
    /// Per-layer O2 mole fractions after the step (path order).
    pub layer_o2_mole_fraction: Vec<f64>,
}

/// The hearth: ordered gas layers along the path (the step-3b
/// stratified parcel; one layer is the shipped single parcel,
/// bit-for-bit the same aggregate `gas`), its fuel lumps, and the
/// stated config. Gas chemistry is the parcel equilibrium
/// (`equilibrate(Fixed::Hp)`, research 5.3) chosen by the step-3
/// spike recorded in ADR-0065, run per layer.
#[derive(Debug)]
pub struct Hearth {
    pub cfg: HearthConfig,
    pub sys: System,
    /// Aggregate gas parcel (sum of `layers`; layer 0 itself when
    /// there is one layer) — what shipped callers read.
    pub gas: GasLump,
    /// Layer gas lumps along the path (inlet first). Invariant:
    /// non-empty; the private parallel vecs below are reconciled
    /// to `layers`/`lumps` lengths at every step start, so callers
    /// may push/pop either pub vec between steps.
    pub layers: Vec<GasLump>,
    pub lumps: Vec<HearthLump>,
    /// Ash sink (kg): ash mass retired from spent lumps (their
    /// sensible heat transfers to the layer gas feed; the ash mass
    /// itself lands here, never silently dropped — Law 3).
    pub ash_kg: f64,
    pub reaction: Reaction,
    pub emissivity: f64,
    idx_o2: usize,
    idx_n2: usize,
    idx_co: usize,
    idx_co2: usize,
    idx_h2o: usize,
    idx_h2: usize,
    idx_ch4: usize,
    idx_cgr: usize,
    /// Each lump's fraction along the gas path (0 inlet, 1 outlet),
    /// parallel to `lumps` (reconciled at step start, see `layers`).
    lump_fractions: Vec<f64>,
    /// Boudouard subset system {CO, CO2, N2, C(gr)} (step 3b; no O2 —
    /// the inlet parcel's oxygen is accounted separately, see finish).
    sys_boud: System,
    boud_idx: (usize, usize, usize, usize),
    warm_layers: Vec<Option<(Vec<f64>, f64)>>,
    warm_boud: Vec<Option<Vec<f64>>>,
}


fn hearth_systems() -> &'static (System, System) {
    use std::sync::OnceLock;
    static SYS: OnceLock<(System, System)> =
        OnceLock::new();
    SYS.get_or_init(|| {
        let t = creeer_materials::species::SpeciesTable::reference();
        let sys = System::new(&t, &HEARTH_SPECIES).expect("the hearth species subset is in the table");
        let boud = System::new(&t, &["CO", "CO2", "N2", "C(gr)"]).expect("the Boudouard subset is in the table");
        (sys, boud)
    })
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
                && cfg.wall_conductance_w_per_k >= 0.0
                && !lumps.is_empty()
                && lumps.iter().all(|h| {
                    h.radius_m > 0.0
                        && h.radiation_area_m2 >= 0.0
                        && h.radiation_area_m2.is_finite()
                        && h.velocity_scale >= 0.0
                        && h.velocity_scale.is_finite()
                }),
            "a hearth needs a volume, an ambient, a bed and stated links"
        );
        let sys = hearth_systems().0.clone();
        let idx = |name: &str| sys.index(name).expect("subset species");
        let (i_o2, i_n2, i_co, i_co2, i_h2o, i_h2, i_ch4, i_cgr) = (
            idx("O2"),
            idx("N2"),
            idx("CO"),
            idx("CO2"),
            idx("H2O"),
            idx("H2"),
            idx("CH4"),
            idx("C(gr)"),
        );
        let mut moles = vec![0.0; sys.species.len()];
        let total = cfg.pressure_pa * cfg.volume_m3 / (R * cfg.ambient_k);
        moles[i_o2] = total * cfg.oxygen_mole_fraction;
        moles[i_n2] = total * (1.0 - cfg.oxygen_mole_fraction);
        // Boudouard subset (step 3b): CO/CO2/N2 over condensed carbon.
        let sys_boud = hearth_systems().1.clone();
        let bidx = |name: &str| sys_boud.index(name).expect("subset species");
        let boud_idx = (bidx("CO"), bidx("CO2"), bidx("N2"), bidx("C(gr)"));
        // Default path fractions: equal index bands (today's rigs).
        let n = lumps.len() as f64;
        let lump_fractions: Vec<f64> = (0..lumps.len()).map(|i| (i as f64 + 0.5) / n).collect();
        let gas = GasLump {
            moles,
            temperature_k: cfg.ambient_k,
            pressure_pa: cfg.pressure_pa,
            volume_m3: cfg.volume_m3,
        };
        Self {
            layers: vec![gas.clone()],
            gas,
            ash_kg: 0.0,
            cfg,
            sys,
            lumps,
            reaction,
            emissivity,
            idx_o2: i_o2,
            idx_n2: i_n2,
            idx_co: i_co,
            idx_co2: i_co2,
            idx_h2o: i_h2o,
            idx_h2: i_h2,
            idx_ch4: i_ch4,
            idx_cgr: i_cgr,
            lump_fractions,
            sys_boud,
            boud_idx,
            warm_layers: vec![None],
            warm_boud: vec![None],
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

    /// Mean temperature of the fuel lumps now (K); an empty bed (all
    /// lumps retired spent) reads the gas parcel temperature.
    pub fn bed_temperature_k(&self) -> f64 {
        if self.lumps.is_empty() {
            return self.gas.temperature_k;
        }
        let n = self.lumps.len() as f64;
        self.lumps
            .iter()
            .map(|h| h.lump.temperature_k())
            .sum::<f64>()
            / n
    }

    /// Char carbon held in the solids now (mol of carbon; born char is
    /// booked as pure carbon, virgin carbon by the row composition).
    pub fn solid_carbon_mol(&self) -> f64 {
        let m_c = creeer_materials::elements::atomic_weight(6) * 1e-3;
        self.lumps
            .iter()
            .map(|h| (h.lump.char_kg() + h.lump.virgin_kg() * self.reaction.elements.carbon) / m_c)
            .sum()
    }

    /// Sensible enthalpy held in the solids now (J, row curves).
    pub fn solid_sensible_j(&self) -> f64 {
        self.lumps.iter().map(|h| h.lump.sensible_joules()).sum()
    }

    /// Gas enthalpy now (J, chem curve from the elements at 298.15 K).
    pub fn gas_enthalpy_j(&self) -> f64 {
        self.sys.enthalpy(&self.gas.moles, self.gas.temperature_k)
    }
}

mod booking;
mod finish;
mod state;
mod step;
mod strata;

pub use state::{HearthLumpState, HearthState};
pub use strata::LayerGas;
