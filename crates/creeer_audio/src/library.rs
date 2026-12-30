//! What sounds are made of (`data/sound/`, ADR-0037 decision 1): every engineering material as
//! it rings (its E, G and density, its loss factor), how it cracks and creaks, the grounds, what
//! drives a fastener, and how the game hears.

use crate::acoustic::{Acoustic, pressure};
use crate::mixer::Settings;
use creeer_data::Data;
use creeer_data::merge::ron_list;
use creeer_materials::MaterialTable;
use serde::Deserialize;

/// How a material breaks (`materials.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crack {
    pub seconds: f64,
    pub grains: f64,
    pub exponent: f64,
    pub vibration: f64,
}

/// How a material creaks under load (`materials.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Creak {
    pub onset: f64,
    pub rate: f64,
    pub energy: f64,
}

/// An entry of `materials.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundEntry {
    pub material: String,
    #[serde(default)]
    pub loss: Option<f64>,
    #[serde(default)]
    pub crack: Option<Crack>,
    #[serde(default)]
    pub creak: Option<Creak>,
}

/// A ground underfoot (`grounds.ron`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ground {
    pub rock: String,
    pub modulus: f64,
    pub grain: f64,
    pub grains: f64,
    pub shift: f64,
    pub grain_modulus: f64,
}

/// What drives a fastener home (`drivers.ron`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Driver {
    pub fastener: String,
    pub head: String,
    pub mass: f64,
    pub size: (f64, f64, f64),
    pub speed: f64,
    pub blows: u32,
}

/// The heel's strike (`hearing.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heel {
    pub mass: f64,
    pub speed: f64,
    pub sole: f64,
}

/// The wind (`hearing.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wind {
    pub speed: f64,
    pub roughness: f64,
    pub level: f64,
}

/// How the game hears (`hearing.ron`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hearing {
    pub voices: usize,
    pub floor: f64,
    pub headroom: f64,
    pub window: f64,
    pub release: f64,
    pub threshold: f64,
    pub range: f64,
    pub structures: String,
    pub tools: String,
    pub heel: Heel,
    pub wind: Wind,
    pub default_crack: Crack,
}

impl Hearing {
    /// Every field the mixer settings are worked out of, finite and in its sane range
    /// (dB SPL / dB). NaN comparisons pass the plain `<= 0.0` shape of check, and a NaN
    /// release or an underflowing floor poisons the mixer's window forever, so finiteness
    /// is required explicitly beside each range. The ranges also keep the derived
    /// settings (`pressure`, `10^(dB/20)`) finite.
    pub(crate) fn validate(&self) -> Result<(), String> {
        if !(1..=128).contains(&self.voices) {
            return Err("sound/hearing.ron: voices must be 1-128".into());
        }
        let db = |name: &str, v: f64, lo: f64, hi: f64| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!(
                    "sound/hearing.ron: {name} must be finite, {lo}..={hi} dB"
                ))
            }
        };
        db("floor", self.floor, 0.0, 200.0)?;
        db("headroom", self.headroom, 0.0, 120.0)?;
        db("window", self.window, 0.0, 240.0)?;
        db("threshold", self.threshold, 0.0, 200.0)?;
        if !self.release.is_finite() || self.release <= 0.0 || self.release > 3600.0 {
            return Err(
                "sound/hearing.ron: release must be finite, above 0 and at most 3600 s".into(),
            );
        }
        if !self.range.is_finite() || self.range <= 0.0 {
            return Err("sound/hearing.ron: range must be finite and above 0".into());
        }
        Ok(())
    }
}

/// A material as it sounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Matter {
    pub id: String,
    pub acoustic: Acoustic,
    /// Its strength (Pa): the stress it breaks at (for the strain energy a breaking member held).
    pub strength: f64,
    pub crack: Crack,
    pub creak: Option<Creak>,
}

/// A toothed or edged thing working a solid (`strokes.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strokes {
    pub jitter: f64,
    pub contact: f64,
    pub wref: f64,
    pub rough: f64,
    pub tear_per: f64,
    pub tool_share: f64,
    pub len: f64,
    pub click_share: f64,
}

impl Strokes {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if !self.jitter.is_finite()
            || !(0.0..=1.0).contains(&self.jitter)
            || !self.contact.is_finite()
            || self.contact <= 0.0
            || !self.wref.is_finite()
            || self.wref <= 0.0
            || !self.rough.is_finite()
            || self.rough <= 0.0
            || !self.tear_per.is_finite()
            || self.tear_per < 0.0
            || !self.tool_share.is_finite()
            || !(0.0..=1.0).contains(&self.tool_share)
            || !self.len.is_finite()
            || self.len <= 0.0
            || !self.click_share.is_finite()
            || !(0.0..=1.0).contains(&self.click_share)
        {
            return Err("sound/strokes.ron: a field out of range".into());
        }
        Ok(())
    }
}

/// A fire (`fire.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FireData {
    pub roar: f64,
    pub hiss: f64,
    pub roar_f: f64,
    pub hiss_f: f64,
    pub crackle: f64,
    pub level: f64,
    pub flow_ref: f64,
    pub pop_gain: f64,
    pub pop_contact: f64,
    pub pop_corner: f64,
}

impl FireData {
    pub(crate) fn validate(&self) -> Result<(), String> {
        let db = |name: &str, v: f64, lo: f64, hi: f64| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("sound/fire.ron: {name} must be finite, {lo}..={hi}"))
            }
        };
        db("roar", self.roar, 20.0, 20_000.0)?;
        db("hiss", self.hiss, 20.0, 20_000.0)?;
        if !self.roar_f.is_finite()
            || !(0.0..=1.0).contains(&self.roar_f)
            || !self.hiss_f.is_finite()
            || !(0.0..=1.0).contains(&self.hiss_f)
            || self.roar_f + self.hiss_f > 1.0
        {
            return Err("sound/fire.ron: the shares must sum to at most 1".into());
        }
        db("crackle", self.crackle, 0.0, 10_000.0)?;
        db("level", self.level, 0.0, 200.0)?;
        if !self.flow_ref.is_finite() || self.flow_ref <= 0.0 {
            return Err("sound/fire.ron: flow_ref must be above 0".into());
        }
        db("pop_gain", self.pop_gain, 0.0, 1e6)?;
        db("pop_contact", self.pop_contact, 1e-8, 1.0)?;
        db("pop_corner", self.pop_corner, 20.0, 20_000.0)?;
        Ok(())
    }
}

/// Everything sounds are made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub matters: Vec<Matter>,
    pub grounds: Vec<Ground>,
    pub drivers: Vec<Driver>,
    pub hearing: Hearing,
    pub strokes: Strokes,
    pub fire: FireData,
}

/// Room temperature (°C): the material's constants taken there.
const ROOM: f64 = 20.0;

impl Library {
    /// The sound data of `data`'s packs.
    ///
    /// # Errors
    /// If a file does not load, or an entry names what is not there.
    pub fn from_data(data: &Data) -> Result<Self, String> {
        let materials = MaterialTable::from_data(data)?;
        let entries = (data.table("sound materials", "sound/materials.ron"))
            .merge(ron_list, |e: &SoundEntry| &e.material)
            .map_err(|e| e.to_string())?;
        let grounds = (data.table("sound grounds", "sound/grounds.ron"))
            .merge(ron_list, |g: &Ground| &g.rock)
            .map_err(|e| e.to_string())?;
        let drivers = (data.table("sound drivers", "sound/drivers.ron"))
            .merge(ron_list, |d: &Driver| &d.fastener)
            .map_err(|e| e.to_string())?;
        let hearing: Hearing =
            ron::from_str(data.file("sound/hearing.ron").map_err(|e| e.to_string())?)
                .map_err(|e| format!("sound/hearing.ron: {e}"))?;
        let strokes: Strokes =
            ron::from_str(data.file("sound/strokes.ron").map_err(|e| e.to_string())?)
                .map_err(|e| format!("sound/strokes.ron: {e}"))?;
        let fire: FireData =
            ron::from_str(data.file("sound/fire.ron").map_err(|e| e.to_string())?)
                .map_err(|e| format!("sound/fire.ron: {e}"))?;
        for e in &entries {
            if materials.get(&e.material).is_none() {
                return Err(format!("sound/materials.ron: no material {}", e.material));
            }
        }
        let matters = (materials.all().iter())
            .map(|m| {
                let entry = entries.iter().find(|e| e.material == m.id);
                let s = m.structural(ROOM + 273.15);
                Matter {
                    id: m.id.clone(),
                    acoustic: Acoustic {
                        youngs: s.youngs_modulus,
                        shear: s.shear_modulus,
                        density: s.density,
                        loss: entry.and_then(|e| e.loss).unwrap_or(s.damping),
                    },
                    strength: s.ultimate_strength,
                    crack: entry.and_then(|e| e.crack).unwrap_or(hearing.default_crack),
                    creak: entry.and_then(|e| e.creak),
                }
            })
            .collect();
        let library = Self {
            matters,
            grounds,
            drivers,
            hearing,
            strokes,
            fire,
        };
        library.check()?;
        Ok(library)
    }

    /// The base pack's.
    ///
    /// # Panics
    /// If the shipped sound data is broken (a test keeps it whole).
    pub fn base() -> Self {
        Self::from_data(&Data::base()).expect("the shipped sound data loads")
    }

    /// Every entry within its range, and what it names there.
    fn check(&self) -> Result<(), String> {
        let h = &self.hearing;
        for name in [&h.structures, &h.tools] {
            self.matter(name)
                .ok_or(format!("sound/hearing.ron: no material {name}"))?;
        }
        h.validate()?;
        self.strokes.validate()?;
        self.fire.validate()?;
        if !self.grounds.iter().any(|g| g.rock == "default") {
            return Err("sound/grounds.ron: no default ground".into());
        }
        for g in &self.grounds {
            if g.modulus <= 0.0 || g.grain <= 0.0 || g.grains < 0.0 || g.grain_modulus <= 0.0 {
                return Err(format!("sound/grounds.ron: {} out of range", g.rock));
            }
        }
        for d in &self.drivers {
            self.matter(&d.head)
                .ok_or(format!("sound/drivers.ron: no material {}", d.head))?;
            if d.mass <= 0.0 || d.speed <= 0.0 || d.blows == 0 {
                return Err(format!("sound/drivers.ron: {} out of range", d.fastener));
            }
        }
        for m in &self.matters {
            let c = m.crack;
            let a = m.acoustic;
            if !(a.loss > 0.0 && a.loss < 1.0)
                || c.seconds <= 0.0
                || c.grains < 1.0
                || c.exponent <= 1.0
                || c.exponent >= 2.0
                || !(0.0..=1.0).contains(&c.vibration)
            {
                return Err(format!("sound: material {} out of range", m.id));
            }
            if let Some(k) = m.creak
                && (!(0.0..1.0).contains(&k.onset) || k.rate <= 0.0 || k.energy <= 0.0)
            {
                return Err(format!("sound: {}'s creak out of range", m.id));
            }
        }
        Ok(())
    }

    /// The material `id`.
    pub fn matter(&self, id: &str) -> Option<&Matter> {
        self.matters.iter().find(|m| m.id == id)
    }

    /// The material nearest a body's Young's modulus (Pa) and density (kg/m³), by their ratios:
    /// what a body the client is told only these of is made of.
    pub fn nearest(&self, youngs: f64, density: f64) -> &Matter {
        let off = |m: &Matter| {
            let e = (youngs.max(1.0) / m.acoustic.youngs).ln();
            let d = (density.max(1.0) / m.acoustic.density).ln();
            e * e + d * d
        };
        (self.matters.iter())
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .expect("the materials are never empty (check)")
    }

    /// The ground of rock `name` (or the default).
    pub fn ground(&self, name: &str) -> &Ground {
        (self.grounds.iter().find(|g| g.rock == name))
            .or_else(|| self.grounds.iter().find(|g| g.rock == "default"))
            .expect("a default ground (check)")
    }

    /// What drives fastener `name`, if anything does.
    pub fn driver(&self, name: &str) -> Option<&Driver> {
        self.drivers.iter().find(|d| d.fastener == name)
    }

    /// The material built structures sound as.
    pub fn structures(&self) -> &Matter {
        self.matter(&self.hearing.structures).expect("checked")
    }

    /// The material tools' heads sound as.
    pub fn tools(&self) -> &Matter {
        self.matter(&self.hearing.tools).expect("checked")
    }

    /// The mixer's settings.
    #[allow(clippy::cast_possible_truncation)] // Pa and factors
    pub fn settings(&self) -> Settings {
        let h = &self.hearing;
        Settings {
            voices: h.voices,
            floor: pressure(h.floor) as f32,
            headroom: 10f64.powf(h.headroom / 20.0) as f32,
            window: 10f64.powf(h.window / 20.0) as f32,
            release: h.release as f32,
            threshold: pressure(h.threshold) as f32,
        }
    }
}
