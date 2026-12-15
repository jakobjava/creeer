//! Hot sites (G3.2 metal S2 as built, ADR-0056 addendum): one charcoal bed
//! parcel ([`creeer_sim::hearth::Hearth`], the system the fire step-3 spike
//! shipped in ADR-0065 — this brief's binding parcel adaptation reads every
//! "Reactor" in the research's S2 text as this sim hearth step) heating one
//! crucible charge pool ([`LiquidPool`]) through the crucible's outer wall.
//! A site is discovered from matter (see `hot_site_discover.rs`), never
//! declared: this type only steps what discovery grouped.
//!
//! Operator split per step (stated, deterministic): (1) the hearth parcel
//! steps the bed and gas against the stated `airflow_m3_s`; (2) the charge
//! exchanges radiation with the bed over the crucible's outer exchange area
//! at the post-step bed temperature and the step-start charge temperature.
//! The exchange is net radiation, `eps_c * sigma * A * (T_bed^4 - T_charge^4)`
//! (the crucible as a small object in a hot cavity, Incropera's rule; the
//! emissivity is the crucible material row's, the area is stated from the
//! piece geometry by the builder). Positive exchange (bed to charge) is
//! booked against the hearth's own radiation book — that share of the bed's
//! booked radiation to the surroundings is intercepted by the crucible
//! instead of escaping, so it is capped at `radiation_j` and the bed lumps
//! are not charged twice. Negative exchange (hot charge, cooler bed) is the
//! charge's own loss refunded into the bed lumps' sensible enthalpy. Gas
//! convection to the crucible and contact conduction through the bed are
//! deferred v1 channels (ADR-0056 addendum, future-improvements).
//!
//! Ledger (the identity the tests close to 1e-6 over ten minutes):
//! `dH_solid + dH_gas + dH_charge = air - exhaust - radiation - wall +
//! correction + exchange_pos`, where the first six terms are the hearth
//! parcel's own books (ADR-0065) summed over the run, `dH_solid` includes
//! any back-radiation refund, and `exchange_pos` is the summed positive
//! exchange — the intercepted share of the booked radiation, now held in
//! the charge. Rearranged: the air/exhaust/chemical books feed the charge
//! enthalpy rise plus the wall and (unintercepted) radiation losses plus
//! what the bed and gas themselves gain or lose. Units: m3/s, m2, W, J, K.

use super::hot_site_data::ReductionTable;
use super::hot_site_reduce::{ReduceOutcome, ReductionBook};
use creeer_materials::MaterialTable;
use creeer_math::det;
use creeer_sim::hearth::{Hearth, HearthOutput};
use creeer_sim::items::Bulk;
use creeer_sim::items::pool::LiquidPool;
use creeer_thermal::STEFAN_BOLTZMANN;
use std::sync::Arc;

/// The hot-site step (s): a 10 Hz thermal island beside the 60 Hz tick
/// (ADR-0016 multi-rate coupling; research section 4's perf budget). The
/// server tick calls it every sixth tick.
pub const HOT_DT_S: f64 = 0.1;

/// Sleep threshold (K), 200 degC: below it at both the bed and the charge a
/// site steps nothing — no kinetics runs (char oxidation is negligible
/// there) and the radiation exchange is under a watt at these areas. Sleep
/// is only a scheduler optimisation: the state is bit-identical while
/// asleep, and either lump reaching the threshold wakes the site.
pub const SLEEP_K: f64 = 200.0 + 273.15;

/// One step's book: the hearth parcel's named joules passed through, plus
/// the charge exchange this step (signed, into the charge).
#[derive(Clone, Debug, PartialEq)]
pub struct SiteOutput {
    /// Nothing stepped (both bed and charge below [`SLEEP_K`]).
    pub asleep: bool,
    pub bed_temperature_k: f64,
    pub gas_temperature_k: f64,
    pub charge_temperature_k: f64,
    /// Radiative exchange into the charge this step (J, signed).
    pub exchange_j: f64,
    /// The parcel's books this step (J; zero while asleep).
    pub radiation_j: f64,
    pub wall_loss_j: f64,
    pub air_enthalpy_j: f64,
    pub exhaust_enthalpy_j: f64,
    pub transfer_correction_j: f64,
    /// Exhaust parcel this step (mol) and its CO share, from the hearth book.
    pub exhaust_total_mol: f64,
    pub exhaust_co_mol: f64,
    pub exhaust_co2_mol: f64,
    /// CO mole fraction of the gas parcel now (state, not a flow book): the
    /// starved-air witness when the exhaust parcel itself is near empty.
    pub gas_co_mole_fraction: f64,
    /// Reaction heat booked into the charge this step (J, signed; S3
    /// conversion only, zero on the S2 metal-charge path).
    pub reaction_heat_j: f64,
    /// Calcination moles this step (mol of reactant decomposed).
    pub calcined_mol: f64,
    /// Oxide moles reduced this step (mol, all reduction rows).
    pub reduced_mol: f64,
    /// Calcination CO2 booked into the top layer this step (mol).
    pub co2_booked_mol: f64,
    /// Calcination H2O booked into the top layer this step (mol).
    pub h2o_booked_mol: f64,
}

impl SiteOutput {
    pub(super) fn asleep(bed_k: f64, gas_k: f64, charge_k: f64, gas_co: f64) -> Self {
        Self {
            asleep: true,
            bed_temperature_k: bed_k,
            gas_temperature_k: gas_k,
            charge_temperature_k: charge_k,
            exchange_j: 0.0,
            radiation_j: 0.0,
            wall_loss_j: 0.0,
            air_enthalpy_j: 0.0,
            exhaust_enthalpy_j: 0.0,
            transfer_correction_j: 0.0,
            exhaust_total_mol: 0.0,
            exhaust_co_mol: 0.0,
            exhaust_co2_mol: 0.0,
            gas_co_mole_fraction: gas_co,
            reaction_heat_j: 0.0,
            calcined_mol: 0.0,
            reduced_mol: 0.0,
            co2_booked_mol: 0.0,
            h2o_booked_mol: 0.0,
        }
    }

    fn stepped(
        out: &HearthOutput,
        exchange_j: f64,
        charge_k: f64,
        gas_co: f64,
        outcome: &ReduceOutcome,
    ) -> Self {
        Self {
            asleep: false,
            bed_temperature_k: out.bed_temperature_k,
            gas_temperature_k: out.gas_temperature_k,
            charge_temperature_k: charge_k,
            exchange_j,
            radiation_j: out.radiation_j,
            wall_loss_j: out.wall_loss_j,
            air_enthalpy_j: out.air_enthalpy_j,
            exhaust_enthalpy_j: out.exhaust_enthalpy_j,
            transfer_correction_j: out.transfer_correction_j,
            exhaust_total_mol: out.exhaust_total_mol,
            exhaust_co_mol: out.exhaust_co_mol,
            exhaust_co2_mol: out.exhaust_co2_mol,
            gas_co_mole_fraction: gas_co,
            reaction_heat_j: outcome.reaction_heat_j,
            calcined_mol: outcome.calcined_mol,
            reduced_mol: outcome.reduced_mol,
            co2_booked_mol: outcome.co2_mol,
            h2o_booked_mol: outcome.h2o_mol,
        }
    }
}

/// One hot site: a hearth parcel (bed lumps + gas), its charge pool, the
/// stated airflow into the bed (m3/s at ambient conditions; a rig states it
/// in tests, a future air mover will — this one field is the whole
/// interface), the crucible's outer exchange area (m2, from its piece
/// geometry) and its material emissivity.
#[derive(Debug)]
pub struct HotSite {
    pub(super) hearth: Hearth,
    pub(super) charge: LiquidPool,
    /// Reduction pack table (S3): `Some` only on species-named ore
    /// charges; metal-row charges keep the exact S2 path.
    pub(super) reduction: Option<Arc<ReductionTable>>,
    /// Cumulative conversion books (S3, `hot_site_reduce.rs`).
    pub(super) book: ReductionBook,
    airflow_m3_s: f64,
    exchange_area_m2: f64,
    crucible_emissivity: f64,
}

impl HotSite {
    /// A site of `hearth` around `charge`, exchanging over `exchange_area_m2`
    /// at `crucible_emissivity`, fed `airflow_m3_s` of air.
    pub fn new(
        hearth: Hearth,
        charge: LiquidPool,
        exchange_area_m2: f64,
        crucible_emissivity: f64,
        airflow_m3_s: f64,
    ) -> Self {
        assert!(
            exchange_area_m2 > 0.0
                && (0.0..=1.0).contains(&crucible_emissivity)
                && airflow_m3_s >= 0.0
                && airflow_m3_s.is_finite(),
            "a hot site needs an exchange area, an emissivity and an airflow"
        );
        Self {
            hearth,
            charge,
            reduction: None,
            book: ReductionBook::default(),
            airflow_m3_s,
            exchange_area_m2,
            crucible_emissivity,
        }
    }

    /// The stated airflow into the bed (m3/s).
    pub fn airflow_m3_s(&self) -> f64 {
        self.airflow_m3_s
    }

    /// Restates the airflow (a rig, or later an air mover, drives the site
    /// through this one field). The setter is the stated bellows seam
    /// (fire step 5): no production caller exists until that branch
    /// discovers an air mover, so the allowance is deliberate.
    #[allow(dead_code)]
    pub fn set_airflow_m3_s(&mut self, airflow_m3_s: f64) {
        assert!(
            airflow_m3_s >= 0.0 && airflow_m3_s.is_finite(),
            "airflow is a nonnegative volume rate"
        );
        self.airflow_m3_s = airflow_m3_s;
    }

    /// Mean bed temperature now (K).
    pub fn bed_temperature_k(&self) -> f64 {
        self.hearth.bed_temperature_k()
    }

    /// Bed mass now (kg): the lumps' total, ash and unburnt char included.
    pub fn bed_mass_kg(&self) -> f64 {
        // Lumps plus the hearth ash sink (retired ash stays in the bed pile).
        self.hearth
            .lumps
            .iter()
            .map(|h| h.lump.mass_kg())
            .sum::<f64>()
            + self.hearth.ash_kg
    }

    /// The gas parcel temperature now (K).
    pub(super) fn hearth_gas_temperature_k(&self) -> f64 {
        self.hearth.gas.temperature_k
    }

    /// Charge temperature now (K). Test-facing since stale compares
    /// whole bulks (fix round 1 B2); the allowance is deliberate.
    #[allow(dead_code)]
    pub fn charge_temperature_k(&self) -> f64 {
        self.charge.temperature_k()
    }

    /// The charge as the bulk it wraps (its temperature, phase and heat
    /// capacity are the pool's current book).
    pub fn charge_bulk(&self) -> &Bulk {
        self.charge.bulk()
    }

    /// CO mole fraction of the gas parcel now (0 for an empty parcel).
    pub(super) fn gas_co_fraction(&self) -> f64 {
        match self.hearth.sys.index("CO") {
            Some(j) => self.hearth.gas.mole_fraction(&self.hearth.sys, j),
            None => 0.0,
        }
    }

    /// Steps the site `dt` seconds. `table` resolves the charge pool's alloy
    /// curve; a charge with no buildable curve exchanges nothing (its heat
    /// has nowhere booked to go) while the bed still steps.
    pub fn step(&mut self, dt: f64, table: &MaterialTable) -> SiteOutput {
        assert!(
            dt > 0.0 && dt.is_finite(),
            "a hot-site step needs a duration"
        );
        let bed0 = self.hearth.bed_temperature_k();
        let charge0 = self.charge.temperature_k();
        if bed0 < SLEEP_K && charge0 < SLEEP_K {
            return SiteOutput::asleep(
                bed0,
                self.hearth.gas.temperature_k,
                charge0,
                self.gas_co_fraction(),
            );
        }
        let out = self.hearth.step(dt, self.airflow_m3_s());
        let mut exchange_j = 0.0;
        if self.charge.alloy_enthalpy(table).is_some() {
            let q_w = self.crucible_emissivity
                * STEFAN_BOLTZMANN
                * self.exchange_area_m2
                * (det::pow(out.bed_temperature_k, 4.0) - det::pow(charge0, 4.0));
            let q_formula_j = q_w * dt;
            // Positive exchange is intercepted booked radiation (capped at
            // what the bed booked leaving); negative is the charge's own
            // radiation, refunded into the bed lumps below.
            exchange_j = if q_formula_j > 0.0 {
                q_formula_j.min(out.radiation_j.max(0.0))
            } else {
                q_formula_j
            };
            if exchange_j < 0.0 {
                self.refund_bed(-exchange_j);
            }
            // The curve was just built, so the landing cannot refuse.
            let landed = self.charge.add_enthalpy_j(table, exchange_j);
            debug_assert!(landed.is_some(), "pool curve built above");
        } else if self.reduction.is_some() {
            // Species-named ore charge (S3): no alloy curve exists, so
            // the same radiation exchange lands on the bulk's sensible
            // enthalpy (mass x its stored specific heat, which the
            // reduction step re-prices from the species curves each
            // step). Same cap and refund book as the alloy path.
            let q_w = self.crucible_emissivity
                * STEFAN_BOLTZMANN
                * self.exchange_area_m2
                * (det::pow(out.bed_temperature_k, 4.0) - det::pow(charge0, 4.0));
            let q_formula_j = q_w * dt;
            exchange_j = if q_formula_j > 0.0 {
                q_formula_j.min(out.radiation_j.max(0.0))
            } else {
                q_formula_j
            };
            if exchange_j < 0.0 {
                self.refund_bed(-exchange_j);
            }
            let (mass, cp) = {
                let b = self.charge.bulk();
                (b.mass, b.specific_heat)
            };
            if mass > 0.0 && cp > 0.0 {
                self.charge.bulk_mut().temperature += exchange_j / (mass * cp);
            }
        }
        // (3) Conversion at the post-exchange charge temperature (S3;
        // a no-op without a reduction table).
        let outcome = if self.reduction.is_some() {
            self.reduce_step(dt, table)
        } else {
            ReduceOutcome::default()
        };
        SiteOutput::stepped(
            &out,
            exchange_j,
            self.charge.temperature_k(),
            self.gas_co_fraction(),
            &outcome,
        )
    }

    /// The hearth parcel's exact continuation state (fire step 9:
    /// fuel books, gas layers, warm starts — see
    /// `creeer_sim::hearth::HearthState`).
    pub(super) fn hearth_snapshot(&self) -> creeer_sim::hearth::HearthState {
        self.hearth.snapshot()
    }

    /// The site fields a save keeps beside the hearth state
    /// (airflow m3/s, exchange area m2, crucible emissivity).
    pub(super) fn site_fields(&self) -> (f64, f64, f64) {
        (
            self.airflow_m3_s,
            self.exchange_area_m2,
            self.crucible_emissivity,
        )
    }

    /// Restores a saved hearth and its site fields (fire step 9):
    /// the parcel history a rebuild from bulks cannot re-derive.
    pub(super) fn restore_hearth(
        &mut self,
        hearth: creeer_sim::hearth::Hearth,
        airflow_m3_s: f64,
        exchange_area_m2: f64,
        crucible_emissivity: f64,
    ) {
        self.hearth = hearth;
        self.airflow_m3_s = airflow_m3_s;
        self.exchange_area_m2 = exchange_area_m2;
        self.crucible_emissivity = crucible_emissivity;
    }

    /// Settles `joules` into the bed lumps by mass share (the back-radiation
    /// refund above): each lump's sensible enthalpy rises by its share, so
    /// the bed gains exactly `joules` and no lump's book double-counts.
    fn refund_bed(&mut self, joules: f64) {
        let total: f64 = self.hearth.lumps.iter().map(|h| h.lump.mass_kg()).sum();
        if total <= 0.0 {
            return;
        }
        for hl in &mut self.hearth.lumps {
            hl.lump.add_sensible_j(joules * hl.lump.mass_kg() / total);
        }
    }
}

#[cfg(test)]
#[path = "hot_site_reduce_tests.rs"]
mod reduce_tests;
#[cfg(test)]
#[path = "hot_site_reduce_tests2.rs"]
mod reduce_tests2;
#[cfg(test)]
#[path = "hot_site_reduce_tests3.rs"]
mod reduce_tests3;
#[cfg(test)]
#[path = "hot_site_tests.rs"]
mod tests;
