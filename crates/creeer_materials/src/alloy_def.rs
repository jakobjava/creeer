//! RON definitions for the alloy curves (split from alloy.rs for the
//! 400-line limit): parsed and range-checked into the family/porosity
//! curves alloy.rs synthesises laws from.

use super::{AlloyFamily, PorosityCurves};
use crate::curve::Curve;
use crate::law::check_bite_flake;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AlloyDef {
    pub(crate) families: Vec<FamilyDef>,
    #[serde(default)]
    pub(crate) porosity: Option<PorosityDef>,
    #[serde(default)]
    pub(crate) niyama_critical: Option<Vec<(f64, f64)>>,
    #[serde(default)]
    pub(crate) hot_flow: Option<Vec<HotDef>>,
    #[serde(default)]
    #[allow(dead_code)]
    pub(crate) sources: Option<String>,
}

/// One hot-flow entry (`hot.rs`): a material or family id, its flow curve
/// against temperature, knee share, compaction exponent, shed phase.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HotDef {
    pub(crate) id: String,
    pub(crate) flow: Vec<(f64, f64)>,
    pub(crate) knee_fraction: f64,
    pub(crate) compaction_k: f64,
    pub(crate) shed: Option<String>,
    pub(crate) sources: String,
}

impl HotDef {
    pub(crate) fn build(self) -> Result<super::hot::HotEntry, String> {
        if self.id.is_empty() {
            return Err("hot_flow: id must be non-empty".into());
        }
        if !(self.knee_fraction > 0.0 && self.knee_fraction <= 1.0) {
            return Err(format!(
                "hot_flow {}: knee_fraction {} outside (0, 1]",
                self.id, self.knee_fraction
            ));
        }
        if !(0.0..=1000.0).contains(&self.compaction_k) {
            return Err(format!(
                "hot_flow {}: compaction_k {} outside [0, 1000]",
                self.id, self.compaction_k
            ));
        }
        if self.shed.as_deref().is_some_and(str::is_empty) {
            return Err(format!("hot_flow {}: shed names no material", self.id));
        }
        let flow = curve_of(self.flow, "hot flow", 1.0e4, 5.0e9)?;
        if let Some((t, _)) = flow
            .points()
            .iter()
            .find(|(t, _)| !(100.0..=4000.0).contains(t))
        {
            return Err(format!(
                "hot_flow {}: flow temperature {t} K outside [100, 4000]",
                self.id
            ));
        }
        Ok(super::hot::HotEntry {
            id: self.id,
            flow,
            knee_fraction: self.knee_fraction,
            compaction_k: self.compaction_k,
            shed: self.shed,
            sources: self.sources,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PorosityDef {
    pub(crate) youngs_factor: Vec<(f64, f64)>,
    pub(crate) yield_factor: Vec<(f64, f64)>,
    pub(crate) ultimate_factor: Vec<(f64, f64)>,
    pub(crate) elongation_factor: Vec<(f64, f64)>,
    pub(crate) hardness_factor: Vec<(f64, f64)>,
    pub(crate) fracture_factor: Vec<(f64, f64)>,
}

impl PorosityDef {
    pub(crate) fn build(self) -> Result<PorosityCurves, String> {
        let factor = |points, what: &str| curve_of(points, what, 0.01, 2.0);
        Ok(PorosityCurves {
            youngs_factor: factor(self.youngs_factor, "youngs_factor")?,
            yield_factor: factor(self.yield_factor, "yield_factor")?,
            ultimate_factor: factor(self.ultimate_factor, "ultimate_factor")?,
            elongation_factor: factor(self.elongation_factor, "elongation_factor")?,
            hardness_factor: factor(self.hardness_factor, "hardness_factor")?,
            fracture_factor: factor(self.fracture_factor, "fracture_factor")?,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FamilyDef {
    pub(crate) id: String,
    pub(crate) base: String,
    pub(crate) solute: String,
    pub(crate) density: Vec<(f64, f64)>,
    pub(crate) liquid_density: Vec<(f64, f64)>,
    pub(crate) youngs: Vec<(f64, f64)>,
    pub(crate) shear: Vec<(f64, f64)>,
    pub(crate) yield_strength: Vec<(f64, f64)>,
    pub(crate) ultimate: Vec<(f64, f64)>,
    pub(crate) elongation: Vec<(f64, f64)>,
    pub(crate) hardness: Vec<(f64, f64)>,
    pub(crate) fracture: Vec<(f64, f64)>,
    pub(crate) solidus: Vec<(f64, f64)>,
    pub(crate) liquidus: Vec<(f64, f64)>,
    pub(crate) latent: Vec<(f64, f64)>,
    pub(crate) shrinkage: Vec<(f64, f64)>,
    pub(crate) restitution: f64,
    pub(crate) bite_across: f64,
    pub(crate) bite_with_grain: f64,
    pub(crate) flake_thick_share: f64,
    pub(crate) flake_aspect: f64,
    pub(crate) flake_plane_tilt: f64,
    pub(crate) flake_extent_cap: f64,
    pub(crate) flake_patch_factor: f64,
    pub(crate) misrun_fraction: f64,
    pub(crate) das: Vec<(f64, f64)>,
    pub(crate) grain: Vec<(f64, f64)>,
    pub(crate) hall_petch: Vec<(f64, f64)>,
    pub(crate) sources: String,
}

pub(crate) fn curve_of(
    points: Vec<(f64, f64)>,
    what: &str,
    lo: f64,
    hi: f64,
) -> Result<Curve, String> {
    let curve = Curve::new(points).map_err(|e| format!("{what}: {e}"))?;
    if let Some((_, v)) = curve.points().iter().find(|(_, v)| !(lo..=hi).contains(v)) {
        return Err(format!("{what}: value {v} outside [{lo}, {hi}]"));
    }
    Ok(curve)
}

impl FamilyDef {
    pub(crate) fn build(self) -> Result<AlloyFamily, String> {
        if self.id.is_empty()
            || self.base.is_empty()
            || self.solute.is_empty()
            || self.base == self.solute
        {
            return Err("family: id/base/solute must be non-empty and distinct".into());
        }
        check_bite_flake(
            [self.bite_across, self.bite_with_grain],
            [
                self.flake_thick_share,
                self.flake_aspect,
                self.flake_plane_tilt,
                self.flake_extent_cap,
                self.flake_patch_factor,
            ],
        )
        .map_err(|e| format!("family: {e}"))?;
        if !(0.0..=1.0).contains(&self.restitution) {
            return Err("family: restitution outside [0, 1]".into());
        }
        if !(0.0..=1.0).contains(&self.misrun_fraction) {
            return Err("family: misrun_fraction outside [0, 1]".into());
        }
        let solidus = curve_of(self.solidus, "solidus", 100.0, 4000.0)?;
        let liquidus = curve_of(self.liquidus, "liquidus", 100.0, 4000.0)?;
        // Every liquidus point must sit at or above the solidus curve there
        // (the two curves share solute-percent points in shipped data; the
        // check samples both at their own points' percents).
        for &(pct, liq) in liquidus.points() {
            if liq + 1e-9 < solidus.at(pct) {
                return Err("family: liquidus below solidus".into());
            }
        }
        Ok(AlloyFamily {
            id: self.id,
            base: self.base,
            solute: self.solute,
            density: curve_of(self.density, "density", 100.0, 30000.0)?,
            liquid_density: curve_of(self.liquid_density, "liquid_density", 100.0, 30000.0)?,
            youngs: curve_of(self.youngs, "youngs", 1.0e6, 1.0e12)?,
            shear: curve_of(self.shear, "shear", 1.0e6, 1.0e12)?,
            yield_strength: curve_of(self.yield_strength, "yield_strength", 1.0e5, 5.0e9)?,
            ultimate: curve_of(self.ultimate, "ultimate", 1.0e5, 5.0e9)?,
            elongation: curve_of(self.elongation, "elongation", 0.0, 2.0)?,
            hardness: curve_of(self.hardness, "hardness", 1.0e6, 2.0e10)?,
            fracture: curve_of(self.fracture, "fracture", 1.0, 1.0e7)?,
            solidus,
            liquidus,
            latent: curve_of(self.latent, "latent", 0.0, 2.0e6)?,
            shrinkage: curve_of(self.shrinkage, "shrinkage", 0.0, 0.1)?,
            restitution: self.restitution,
            bite_across: self.bite_across,
            bite_with_grain: self.bite_with_grain,
            flake_thick_share: self.flake_thick_share,
            flake_aspect: self.flake_aspect,
            flake_plane_tilt: self.flake_plane_tilt,
            flake_extent_cap: self.flake_extent_cap,
            flake_patch_factor: self.flake_patch_factor,
            misrun_fraction: self.misrun_fraction,
            das: curve_of(self.das, "das", 0.0, 0.01)?,
            grain: curve_of(self.grain, "grain", 0.0, 0.01)?,
            hall_petch: curve_of(self.hall_petch, "hall_petch", 0.0, 2.0e9)?,
            sources: self.sources,
        })
    }
}
