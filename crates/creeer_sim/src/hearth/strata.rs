//! Stratified-parcel state and queries (step 3b, ADR-0065 addendum):
//! layer count restated at build, per-lump path fractions (the
//! caller's projection of lump geometry onto the inlet→outlet axis),
//! the aggregate `gas` sync shipped callers read, and the
//! per-position `gas_at` query a charge exchanges with (metal S3).

use super::step::temp_from_enthalpy;
use super::{GasLump, Hearth};
use creeer_chem::System;

/// One layer's gas as a charge at that point along the path sees it
/// (step 3b): moles aligned with the hearth `System`, temperature
/// and pressure. Read-only snapshot; exchanging with it (consuming
/// its CO, heating from its parcel) is the consumer's step (S3).
#[derive(Clone, Debug, PartialEq)]
pub struct LayerGas {
    /// Layer index along the path (0 = inlet cell).
    pub index: usize,
    /// Moles per hearth species (condensed graphite included).
    pub moles: Vec<f64>,
    /// Layer gas temperature (K).
    pub temperature_k: f64,
    /// Layer pressure (Pa; the hearth breathes at ambient).
    pub pressure_pa: f64,
}

impl LayerGas {
    /// Mole fraction of species index `j` in the gas phase (0 if empty).
    pub fn mole_fraction(&self, sys: &System, j: usize) -> f64 {
        let total: f64 = self.moles[..sys.gases].iter().sum();
        if total > 0.0 && j < sys.gases {
            self.moles[j] / total
        } else {
            0.0
        }
    }
}

/// Layer index owning path fraction `f` of `count` layers (f in
/// [0, 1]; 1 belongs to the last layer).
pub(super) fn layer_of_fraction(f: f64, count: usize) -> usize {
    let i = (f * count as f64).floor();
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let i = if i < 0.0 { 0usize } else { i as usize };
    i.min(count.saturating_sub(1))
}

impl Hearth {
    /// Restates the parcel as `count` equal layers along the path
    /// (builder, at build: the aggregate parcel is re-discretised
    /// into equal mole/volume shares at its temperature, so the
    /// aggregate `gas` and every shipped caller see no change at
    /// count 1). The reference rig states 4 (ADR-0065 addendum).
    pub fn with_layer_count(mut self, count: usize) -> Self {
        assert!(count >= 1, "a hearth needs at least one layer");
        if count != self.layers.len() {
            self.sync_aggregate();
            let share: Vec<f64> = self.gas.moles.iter().map(|m| m / count as f64).collect();
            let t0 = self.gas.temperature_k;
            let v0 = self.gas.volume_m3;
            let p = self.cfg.pressure_pa;
            self.layers = (0..count)
                .map(|_| GasLump {
                    moles: share.clone(),
                    temperature_k: t0,
                    pressure_pa: p,
                    volume_m3: v0 / count as f64,
                })
                .collect();
            self.warm_layers = vec![None; count];
            self.warm_boud = vec![None; count];
            self.sync_aggregate();
        }
        self
    }

    /// Layer count along the path (1 = the shipped single parcel).
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    /// States lump `index`'s fraction along the gas path (0 at the
    /// inlet port centroid, 1 at the outlet): the projection the
    /// caller computed from the lump's centre (see the ADR).
    /// Defaults are equal index bands (see `Hearth::new`).
    pub fn set_lump_path_fraction(&mut self, index: usize, fraction: f64) {
        assert!(
            index < self.lumps.len() && fraction.is_finite() && (0.0..=1.0).contains(&fraction),
            "a lump path fraction lies in [0, 1]"
        );
        // Round-2: reconcile here too, so a lump pushed since the
        // last step can be stated before any step runs.
        self.reconcile_parallel_vecs();
        self.lump_fractions[index] = fraction;
    }

    /// Reconciles the private parallel vecs to the pub vec lengths
    /// (round-1 review minor 2): `lumps`/`layers` are pub, so a
    /// caller may push or pop between steps. New lumps take their
    /// index-band fraction `(i+0.5)/n`; removed entries truncate;
    /// warm starts resize with `None`. Called at the start of every
    /// step; a no-op in normal use.
    pub(super) fn reconcile_parallel_vecs(&mut self) {
        let n = self.lumps.len();
        if self.lump_fractions.len() != n {
            let mut f = Vec::with_capacity(n);
            for i in 0..n {
                let band = (i as f64 + 0.5) / n.max(1) as f64;
                f.push(self.lump_fractions.get(i).copied().unwrap_or(band));
            }
            self.lump_fractions = f;
        }
        self.warm_layers.resize_with(self.layers.len(), || None);
        self.warm_boud.resize_with(self.layers.len(), || None);
    }

    /// The layer lump `index` exchanges with (by its path fraction;
    /// an index past the stored fractions — a lump pushed since the
    /// last step — reads its index band until reconciliation).
    pub fn lump_layer(&self, index: usize) -> usize {
        assert!(index < self.lumps.len(), "lump index in range");
        let fallback = (index as f64 + 0.5) / self.lumps.len().max(1) as f64;
        let f = self.lump_fractions.get(index).copied().unwrap_or(fallback);
        layer_of_fraction(f, self.layers.len())
    }

    /// The gas a body seated at `fraction_along_path` sits in: its
    /// layer's composition and temperature (the S3 charge query).
    /// Fractions outside [0, 1] clamp to the end cells.
    pub fn gas_at(&self, fraction_along_path: f64) -> LayerGas {
        assert!(
            fraction_along_path.is_finite(),
            "a path fraction must be finite"
        );
        let f = fraction_along_path.clamp(0.0, 1.0);
        let index = layer_of_fraction(f, self.layers.len());
        let layer = &self.layers[index];
        LayerGas {
            index,
            moles: layer.moles.clone(),
            temperature_k: layer.temperature_k,
            pressure_pa: layer.pressure_pa,
        }
    }

    /// Rebuilds the aggregate `gas` shipped callers read from the
    /// layers (layer 0 itself at one layer, so the degenerate case
    /// is bit-identical; otherwise summed moles at the temperature
    /// holding the summed enthalpy, summed volume).
    pub(super) fn sync_aggregate(&mut self) {
        if self.layers.len() == 1 {
            self.gas = self.layers[0].clone();
            return;
        }
        let mut moles = vec![0.0; self.sys.species.len()];
        let (mut h_tot, mut vol, mut t_num, mut t_den) = (0.0, 0.0, 0.0, 0.0);
        for layer in &self.layers {
            for (m, x) in moles.iter_mut().zip(&layer.moles) {
                *m += *x;
            }
            h_tot += self.sys.enthalpy(&layer.moles, layer.temperature_k);
            vol += layer.volume_m3;
            let n_gas = layer.gas_moles(&self.sys);
            t_num += n_gas * layer.temperature_k;
            t_den += n_gas;
        }
        let guess = if t_den > 0.0 {
            t_num / t_den
        } else {
            self.cfg.ambient_k
        };
        let temperature_k = temp_from_enthalpy(&self.sys, &moles, h_tot, guess);
        self.gas = GasLump {
            moles,
            temperature_k,
            pressure_pa: self.cfg.pressure_pa,
            volume_m3: vol,
        };
    }
}
