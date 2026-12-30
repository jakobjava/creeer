//! The sound data's own structs split out for the line limit: a stroke's constants and a fire's.

use serde::Deserialize;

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
    pub corner_lo: f64,
    pub corner_hi: f64,
    pub first_tooth: f64,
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
            || !self.corner_lo.is_finite()
            || !self.corner_hi.is_finite()
            || self.corner_lo < 20.0
            || self.corner_hi <= self.corner_lo
            || self.corner_hi > 20_000.0
            || !self.first_tooth.is_finite()
            || !(0.0..=1.0).contains(&self.first_tooth)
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
    pub kw: f64,
    pub heat_clamp: f64,
    pub flow_clamp: f64,
    pub moisture_clamp: f64,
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
                Err(format!(
                    "sound/fire.ron: {name} must be finite, {lo}..={hi}"
                ))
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
        if !self.kw.is_finite()
            || self.kw <= 0.0
            || !self.heat_clamp.is_finite()
            || self.heat_clamp <= 0.0
            || !self.flow_clamp.is_finite()
            || self.flow_clamp <= 0.0
            || !self.moisture_clamp.is_finite()
            || self.moisture_clamp <= 0.0
        {
            return Err("sound/fire.ron: the clamps must be above 0".into());
        }
        db("pop_gain", self.pop_gain, 0.0, 1e6)?;
        db("pop_contact", self.pop_contact, 1e-8, 1.0)?;
        db("pop_corner", self.pop_corner, 20.0, 20_000.0)?;
        Ok(())
    }
}
