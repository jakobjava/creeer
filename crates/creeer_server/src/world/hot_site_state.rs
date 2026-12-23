//! A hot site's state: what its bed, gas and charge are now, and how a
//! burning hearth is carried over a rebuild or a save (split from
//! `hot_site.rs` for the 400-line limit).

use super::hot_site::{HotSite, SLEEP_K};
use creeer_sim::hearth::{Heap, Hearth};
use creeer_sim::items::Bulk;
use creeer_sim::items::pool::LiquidPool;

impl HotSite {
    /// A bed burning with no vessel in it (ADR-0127).
    pub(super) fn bed_alone(hearth: Hearth) -> Self {
        let nothing = Bulk {
            mass: 0.0,
            composition: Vec::new(),
            temperature: hearth.cfg.ambient_k,
            specific_heat: 0.0,
            grain: 0.0,
            bulk_density: 1.0,
            phase_fraction_solid: 1.0,
        };
        Self::new(hearth, LiquidPool::from_bulk(nothing), 0.0, 0.0, 0.0)
    }

    pub(super) fn with_heap(mut self, heap: Option<Heap>) -> Self {
        self.heap = heap;
        self
    }

    /// Too cold to burn anywhere, bed and charge.
    pub(super) fn sleeping(&self) -> bool {
        let bed = match self.heap {
            Some(_) => (self.hearth.lumps.iter())
                .map(|h| h.lump.temperature_k())
                .fold(0.0, f64::max),
            None => self.hearth.bed_temperature_k(),
        };
        bed < SLEEP_K && self.charge.temperature_k() < SLEEP_K
    }

    /// Air into the bed now (m3/s): what is blown, and what a loose heap
    /// draws by itself.
    pub(super) fn inflow_m3_s(&self) -> f64 {
        self.airflow_m3_s() + self.heap.map_or(0.0, |h| h.draught_m3_s(&self.hearth))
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

    /// Takes over a hearth that burned on under another build of this site
    /// (a save, a vessel set in the fire or lifted out): the parcel history a
    /// rebuild from bulks cannot re-derive. The vessel's own numbers stay
    /// this build's.
    pub(super) fn restore_hearth(&mut self, hearth: Hearth, airflow_m3_s: f64) {
        let layers = self.hearth.layers.len();
        // (A heap keeps the slabs it was lit with as it burns down.)
        self.hearth = if hearth.layers.len() == layers || self.heap.is_some() {
            hearth
        } else {
            hearth.with_layer_count(layers)
        };
        self.airflow_m3_s = airflow_m3_s;
    }
}
