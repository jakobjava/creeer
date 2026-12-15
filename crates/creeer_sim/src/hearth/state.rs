//! A hearth's exact continuation state (fire step 9): the gas layers
//! (moles/temperature/pressure/volume each), every fuel lump's books
//! with its stated geometry, the path fractions, and the equilibrium
//! warm starts — the last because the parcel's Newton solve starts
//! from them, so a cold restart would land on a neighbour root's
//! last bits, not this hearth's. The species systems, indices,
//! reaction row and emissivity are derived (the reference species
//! table and the bed material row), rebuilt at restore; the config
//! is stated here because the builder measured it from matter a
//! save does not restate. Units as in the parent module.

use super::{GasLump, Hearth, HearthConfig, HearthLump, Port};
use crate::fuel::{FuelLump, FuelState};
use creeer_materials::Material;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

/// One hearth lump's continuation state: its fuel books and the
/// geometry the step reads (particle radius, exposed radiation
/// area, local velocity scale).
#[derive(Clone, Debug, PartialEq)]
pub struct HearthLumpState {
    pub lump: FuelState,
    pub radius_m: f64,
    pub radiation_area_m2: f64,
    pub velocity_scale: f64,
}

/// The exact continuation state of one [`Hearth`] (see module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct HearthState {
    pub cfg: HearthConfig,
    /// Gas layers along the path (inlet first); the aggregate parcel
    /// is recomputed from them at restore, as every step leaves it.
    pub layers: Vec<GasLump>,
    pub lumps: Vec<HearthLumpState>,
    /// Each lump's fraction along the gas path (parallel to `lumps`).
    pub lump_fractions: Vec<f64>,
    /// Equilibrium warm starts per layer (moles, temperature).
    pub warm_layers: Vec<Option<(Vec<f64>, f64)>>,
    /// Boudouard warm starts per layer (moles).
    pub warm_boud: Vec<Option<Vec<f64>>>,
}

impl Hearth {
    /// This hearth's exact continuation state.
    pub fn snapshot(&self) -> HearthState {
        HearthState {
            cfg: self.cfg,
            layers: self.layers.clone(),
            lumps: self
                .lumps
                .iter()
                .map(|h| HearthLumpState {
                    lump: h.lump.state(),
                    radius_m: h.radius_m,
                    radiation_area_m2: h.radiation_area_m2,
                    velocity_scale: h.velocity_scale,
                })
                .collect(),
            lump_fractions: self.lump_fractions.clone(),
            warm_layers: self.warm_layers.clone(),
            warm_boud: self.warm_boud.clone(),
        }
    }

    /// The hearth of `state` over `material`'s row (reaction and
    /// emissivity from the row, as at any build). Panics on a state
    /// that does not fit the row's species system (a corrupt save
    /// refuses at decode first; this guards programmatic callers).
    pub fn from_snapshot(state: HearthState, material: &Material) -> Self {
        let reaction = material
            .reaction
            .clone()
            .expect("a hearth snapshot needs its bed material's reaction row");
        assert!(
            !state.layers.is_empty()
                && state.lumps.len() == state.lump_fractions.len()
                && state.warm_layers.len() == state.layers.len()
                && state.warm_boud.len() == state.layers.len(),
            "a hearth state carries one warm start and fraction per layer and lump"
        );
        let lumps: Vec<HearthLump> = state
            .lumps
            .into_iter()
            .map(|s| HearthLump {
                lump: FuelLump::from_state(s.lump, material),
                radius_m: s.radius_m,
                radiation_area_m2: s.radiation_area_m2,
                velocity_scale: s.velocity_scale,
            })
            .collect();
        let mut hearth = Self::new(state.cfg, lumps, reaction, material.emissivity);
        assert!(
            state
                .layers
                .iter()
                .all(|g| g.moles.len() == hearth.sys.species.len()),
            "gas layers align with the hearth species"
        );
        hearth.layers = state.layers;
        hearth.lump_fractions = state.lump_fractions;
        hearth.warm_layers = state.warm_layers;
        hearth.warm_boud = state.warm_boud;
        hearth.sync_aggregate();
        hearth
    }
}

fn put_moles(w: &mut Writer, moles: &[f64]) {
    w.varint(moles.len() as u64);
    for m in moles {
        w.f64(*m);
    }
}

fn get_moles(r: &mut Reader<'_>) -> Result<Vec<f64>, DecodeError> {
    (0..r.count(8)?)
        .map(|_| r.finite())
        .collect::<Result<Vec<_>, DecodeError>>()
}

impl Encode for Port {
    fn encode(&self, w: &mut Writer) {
        w.f64(self.area_m2);
        w.f64(self.discharge_coeff);
    }
}

impl Decode for Port {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let port = Self {
            area_m2: r.finite()?,
            discharge_coeff: r.finite()?,
        };
        if port.area_m2 < 0.0 || port.discharge_coeff < 0.0 {
            return Err(r.error("port out of range"));
        }
        Ok(port)
    }
}

impl Encode for GasLump {
    fn encode(&self, w: &mut Writer) {
        put_moles(w, &self.moles);
        w.f64(self.temperature_k);
        w.f64(self.pressure_pa);
        w.f64(self.volume_m3);
    }
}

impl Decode for GasLump {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let gas = Self {
            moles: get_moles(r)?,
            temperature_k: r.finite()?,
            pressure_pa: r.finite()?,
            volume_m3: r.finite()?,
        };
        let ok = gas.moles.iter().all(|m| *m >= 0.0)
            && gas.temperature_k > 0.0
            && gas.pressure_pa > 0.0
            && gas.volume_m3 >= 0.0;
        if !ok {
            return Err(r.error("gas lump out of range"));
        }
        Ok(gas)
    }
}

impl Encode for HearthConfig {
    fn encode(&self, w: &mut Writer) {
        for v in [
            self.volume_m3,
            self.ambient_k,
            self.pressure_pa,
            self.oxygen_mole_fraction,
            self.bed_cross_section_m2,
            self.wall_conductance_w_per_k,
        ] {
            w.f64(v);
        }
    }
}

impl Decode for HearthConfig {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let cfg = Self {
            volume_m3: r.finite()?,
            ambient_k: r.finite()?,
            pressure_pa: r.finite()?,
            oxygen_mole_fraction: r.finite()?,
            bed_cross_section_m2: r.finite()?,
            wall_conductance_w_per_k: r.finite()?,
        };
        let ok = cfg.volume_m3 > 0.0
            && cfg.ambient_k > 0.0
            && cfg.pressure_pa > 0.0
            && (0.0..=1.0).contains(&cfg.oxygen_mole_fraction)
            && cfg.bed_cross_section_m2 > 0.0
            && cfg.wall_conductance_w_per_k >= 0.0;
        if !ok {
            return Err(r.error("hearth config out of range"));
        }
        Ok(cfg)
    }
}

impl Encode for HearthLumpState {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.lump);
        w.f64(self.radius_m);
        w.f64(self.radiation_area_m2);
        w.f64(self.velocity_scale);
    }
}

impl Decode for HearthLumpState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let lump: FuelState = r.get()?;
        let hl = Self {
            lump,
            radius_m: r.finite()?,
            radiation_area_m2: r.finite()?,
            velocity_scale: r.finite()?,
        };
        let ok = hl.radius_m > 0.0 && hl.radiation_area_m2 >= 0.0 && hl.velocity_scale >= 0.0;
        if !ok {
            return Err(r.error("hearth lump geometry out of range"));
        }
        Ok(hl)
    }
}

impl Encode for HearthState {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.cfg);
        w.varint(self.layers.len() as u64);
        for layer in &self.layers {
            w.put(layer);
        }
        w.varint(self.lumps.len() as u64);
        for lump in &self.lumps {
            w.put(lump);
        }
        w.varint(self.lump_fractions.len() as u64);
        for f in &self.lump_fractions {
            w.f64(*f);
        }
        w.varint(self.warm_layers.len() as u64);
        for warm in &self.warm_layers {
            match warm {
                Some((moles, t)) => {
                    w.u8(1);
                    put_moles(w, moles);
                    w.f64(*t);
                }
                None => w.u8(0),
            }
        }
        w.varint(self.warm_boud.len() as u64);
        for warm in &self.warm_boud {
            match warm {
                Some(moles) => {
                    w.u8(1);
                    put_moles(w, moles);
                }
                None => w.u8(0),
            }
        }
    }
}

impl Decode for HearthState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let cfg: HearthConfig = r.get()?;
        let layers: Vec<GasLump> = (0..r.count(25)?)
            .map(|_| r.get())
            .collect::<Result<_, _>>()?;
        let lumps: Vec<HearthLumpState> = (0..r.count(120)?)
            .map(|_| r.get())
            .collect::<Result<_, _>>()?;
        let fractions: Vec<f64> = (0..r.count(8)?)
            .map(|_| r.finite())
            .collect::<Result<_, _>>()?;
        if fractions.iter().any(|f| !(0.0..=1.0).contains(f)) {
            return Err(r.error("lump path fraction out of range"));
        }
        let warm_layers: Vec<Option<(Vec<f64>, f64)>> = (0..r.count(1)?)
            .map(|_| match r.u8()? {
                0 => Ok(None),
                1 => Ok(Some((get_moles(r)?, r.finite()?))),
                _ => Err(r.error("unknown warm start tag")),
            })
            .collect::<Result<_, _>>()?;
        let warm_boud: Vec<Option<Vec<f64>>> = (0..r.count(1)?)
            .map(|_| match r.u8()? {
                0 => Ok(None),
                1 => Ok(Some(get_moles(r)?)),
                _ => Err(r.error("unknown warm start tag")),
            })
            .collect::<Result<_, _>>()?;
        if layers.is_empty()
            || fractions.len() != lumps.len()
            || warm_layers.len() != layers.len()
            || warm_boud.len() != layers.len()
        {
            return Err(r.error("hearth state lists disagree"));
        }
        // Mole vectors must fit the species systems they will be read
        // against (the hearth subset and its Boudouard subset in
        // `Hearth::new`): a crafted save refuses here at decode, never
        // by panicking in `from_snapshot` on the first hot step.
        const BOUD_SPECIES: usize = 4; // CO, CO2, N2, C(gr) — `Hearth::new`'s subset
        let species = super::HEARTH_SPECIES.len();
        let fits = layers.iter().all(|g| g.moles.len() == species)
            && warm_layers
                .iter()
                .all(|w| w.as_ref().is_none_or(|(m, _)| m.len() == species))
            && warm_boud
                .iter()
                .all(|w| w.as_ref().is_none_or(|m| m.len() == BOUD_SPECIES));
        if !fits {
            return Err(r.error("hearth mole vectors do not fit the species"));
        }
        Ok(Self {
            cfg,
            layers,
            lumps,
            lump_fractions: fractions,
            warm_layers,
            warm_boud,
        })
    }
}
