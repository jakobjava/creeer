//! Data-driven primary lumber breakdown (G3.1 Phase 4): turns debarked felled logs and rough
//! timbers into riven/sawn planks, hewn square beams, shaved round shafts, and thick cog-slabs.
//!
//! Progression is grounded in real history and physics (`data/woodworking.ron`):
//! - **Stone Age (no metal required):** split (rive) straight-grained logs along the grain into
//!   rough planks, hew logs into square beams, shave poles into round shafts, and split thick
//!   cog-slabs with knapped stone flakes or a bound stone axe (~68 % timber yield, rest chips).
//! - **Metal Hand Tools:** steel axes and bow saws cut 1.9–2.8× faster with cleaner kerfs and
//!   higher yield (~78–88 %, more and thinner boards per log).
//! - **Powered Sawmill (G3.1):** wind/water/crank-driven circular sawbench slices logs into clean
//!   sawn planks (~90 % yield) driven by real shaft torque and RPM.

use crate::items::{Bulk, Form, Piece};
use creeer_data::Data;
use creeer_math::glam::DVec3;

#[path = "woodworking_spec.rs"]
mod spec;
pub use spec::{
    Breakdown, HewSpec, Operation, PATH, RiveSpec, ShaveSpec, SlabSpec, Stock, TierSpec, Tiers,
    ToolTier, Woodworking,
};

impl Woodworking {
    /// Loads `data/woodworking.ron` from the active data packs.
    ///
    /// # Errors
    /// If the file is missing, malformed, or violates physical bounds.
    pub fn from_data(data: &Data) -> Result<Self, String> {
        let text = data.file(PATH).map_err(|e| e.to_string())?;
        let cfg: Self = ron::from_str(text).map_err(|e| format!("{PATH}: {e}"))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Validates all numeric invariants so broken mod data is caught immediately.
    pub fn validate(&self) -> Result<(), String> {
        let pos = |x: f64| x.is_finite() && x > 0.0;
        let check_tier = |name: &str, t: &TierSpec| -> Result<(), String> {
            if !pos(t.work_efficiency)
                || !(0.1..=0.98).contains(&t.yield_share)
                || !pos(t.min_plank_thickness)
                || !(0.0..0.05).contains(&t.kerf_m)
            {
                return Err(format!("{PATH}: invalid tier '{name}'"));
            }
            Ok(())
        };
        if !pos(self.default_cleave) {
            return Err(format!("{PATH}: default_cleave must be positive"));
        }
        for (id, f) in &self.species_cleave {
            if !pos(*f) {
                return Err(format!(
                    "{PATH}: species_cleave for '{id}' must be positive"
                ));
            }
        }
        check_tier("stone", &self.tiers.stone)?;
        check_tier("metal_axe", &self.tiers.metal_axe)?;
        check_tier("metal_saw", &self.tiers.metal_saw)?;
        check_tier("powered_saw", &self.tiers.powered_saw)?;
        if !pos(self.rive.work_j_per_m2)
            || !pos(self.rive.min_radius)
            || self.rive.max_planks < 2
            || !pos(self.hew.work_j_per_m2)
            || !(0.4..0.9).contains(&self.hew.square_ratio)
            || !pos(self.shave.work_j_per_m2)
            || !(0.4..0.98).contains(&self.shave.radius_keep)
            || !pos(self.slab.work_j_per_m2)
            || !pos(self.slab.slab_thickness)
        {
            return Err(format!("{PATH}: invalid operation parameters"));
        }
        Ok(())
    }

    pub fn tier(&self, tier: ToolTier) -> &TierSpec {
        match tier {
            ToolTier::Stone => &self.tiers.stone,
            ToolTier::MetalAxe => &self.tiers.metal_axe,
            ToolTier::MetalSaw => &self.tiers.metal_saw,
            ToolTier::PoweredSaw => &self.tiers.powered_saw,
        }
    }

    /// Relative cleavage/working toughness for `material` (from `species_cleave`, else default).
    pub fn cleave_factor(&self, material: &str) -> f64 {
        self.species_cleave
            .iter()
            .find(|(id, _)| id == material)
            .map_or(self.default_cleave, |(_, f)| *f)
    }

    /// Total effective work (J) required for `op` on `stock` using `tier`.
    pub fn work_required(
        &self,
        stock: &Stock,
        op: Operation,
        tier: ToolTier,
    ) -> Result<f64, String> {
        let cleave = self.cleave_factor(stock.material());
        let eff = self.tier(tier).work_efficiency;
        let area_j = match (stock, op) {
            (Stock::Log { length, radius, .. }, Operation::Rive) => {
                if *radius < self.rive.min_radius {
                    return Err(format!(
                        "log too thin to rive (radius {:.0} mm, need {:.0} mm)",
                        radius * 1e3,
                        self.rive.min_radius * 1e3
                    ));
                }
                (*length * 2.0 * *radius) * self.rive.work_j_per_m2 * cleave
            }
            (Stock::Beam { size, .. }, Operation::Rive) => {
                let thick = size[1].min(size[2]);
                let wide = size[1].max(size[2]);
                let min_t = self.tier(tier).min_plank_thickness;
                if thick < 2.0 * min_t + self.tier(tier).kerf_m {
                    return Err(format!(
                        "too thin to split further ({:.0} mm thick)",
                        thick * 1e3
                    ));
                }
                (size[0] * wide) * self.rive.work_j_per_m2 * cleave
            }
            (Stock::Log { length, radius, .. }, Operation::Hew) => {
                if *radius < self.hew.min_radius {
                    return Err("log too thin to hew into a square beam".into());
                }
                (*length * 4.0 * *radius * self.hew.square_ratio) * self.hew.work_j_per_m2 * cleave
            }
            (Stock::Beam { .. }, Operation::Hew) => {
                return Err("already a squared beam — try Rive (planks) or Shave (shaft)".into());
            }
            (Stock::Log { length, radius, .. }, Operation::Shave) => {
                if *radius < self.shave.min_radius {
                    return Err("too thin to shave into a shaft".into());
                }
                (*length * std::f64::consts::TAU * *radius * 0.5) * self.shave.work_j_per_m2
            }
            (Stock::Beam { size, .. }, Operation::Shave) => {
                let r = 0.5 * size[1].min(size[2]);
                if r < self.shave.min_radius {
                    return Err("too thin to shave into a round shaft".into());
                }
                (size[0] * std::f64::consts::TAU * r * 0.5) * self.shave.work_j_per_m2
            }
            (Stock::Log { length, radius, .. }, Operation::Slab) => {
                if *radius < self.slab.min_radius {
                    return Err(format!(
                        "log too narrow for a cog slab (need diameter >= {:.0} cm)",
                        self.slab.min_radius * 200.0
                    ));
                }
                if *length < self.slab.min_slab_length {
                    return Err("log too short for a cog slab".into());
                }
                (*length * 2.0 * *radius) * self.slab.work_j_per_m2 * cleave
            }
            (Stock::Beam { size, .. }, Operation::Slab) => {
                if size[1].max(size[2]) < 2.0 * self.slab.min_radius {
                    return Err("beam too narrow for a cog slab".into());
                }
                (size[0] * size[1].max(size[2])) * self.slab.work_j_per_m2 * cleave
            }
        };
        Ok((area_j / eff).max(120.0))
    }

    /// Computes exact output lumber pieces and conserved wood-chip bulk for `(stock, op, tier)`.
    pub fn breakdown(
        &self,
        stock: &Stock,
        op: Operation,
        tier: ToolTier,
    ) -> Result<Breakdown, String> {
        let work_joules = self.work_required(stock, op, tier)?;
        let spec = self.tier(tier);
        let mat = stock.material();
        let rho = stock.density();
        let src_mass = stock.mass();
        let max_out_mass = src_mass * spec.yield_share;

        let forms: Vec<Form> = match (stock, op) {
            (Stock::Log { length, radius, .. }, Operation::Rive) => {
                let (usable_d, width) = (2.0 * *radius * 0.84, (2.0 * *radius * 0.78).max(0.08));
                let step = spec.min_plank_thickness + spec.kerf_m;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let n = ((usable_d / step).floor() as usize).clamp(2, self.rive.max_planks);
                #[allow(clippy::cast_precision_loss)]
                let nf = n as f64;
                let raw_t = ((usable_d - (nf - 1.0) * spec.kerf_m) / nf)
                    .max(spec.min_plank_thickness * 0.85);
                let t = (max_out_mass / (rho * nf * *length * width))
                    .min(raw_t)
                    .max(0.018);
                vec![
                    Form::Block {
                        size: DVec3::new(*length, t, width),
                    };
                    n
                ]
            }
            (Stock::Beam { size, .. }, Operation::Rive) => {
                let (thick, wide) = (size[1].min(size[2]), size[1].max(size[2]));
                let raw_t = (0.5 * (thick - spec.kerf_m)).max(0.018);
                let t = (max_out_mass / (rho * 2.0 * size[0] * wide))
                    .min(raw_t)
                    .max(0.015);
                vec![
                    Form::Block {
                        size: DVec3::new(size[0], t, wide),
                    };
                    2
                ]
            }
            (Stock::Log { length, radius, .. }, Operation::Hew) => {
                let side = (2.0 * *radius * self.hew.square_ratio)
                    .min((max_out_mass / (rho * *length)).sqrt())
                    .max(0.04);
                vec![Form::Block {
                    size: DVec3::new(*length, side, side),
                }]
            }
            (Stock::Log { length, radius, .. }, Operation::Shave) => {
                let r = (*radius * self.shave.radius_keep)
                    .min(self.shave.max_shaft_radius)
                    .min((max_out_mass / (rho * std::f64::consts::PI * *length)).sqrt())
                    .max(0.015);
                vec![Form::Rod {
                    radius: r,
                    length: *length,
                }]
            }
            (Stock::Beam { size, .. }, Operation::Shave) => {
                let r = (0.5 * size[1].min(size[2]) * self.shave.radius_keep)
                    .min(self.shave.max_shaft_radius)
                    .min((max_out_mass / (rho * std::f64::consts::PI * size[0])).sqrt())
                    .max(0.015);
                vec![Form::Rod {
                    radius: r,
                    length: size[0],
                }]
            }
            (Stock::Log { length, radius, .. }, Operation::Slab) => {
                let wide = (2.0 * *radius * 0.90).max(0.14);
                let slab_len =
                    (*length).clamp(self.slab.min_slab_length, self.slab.max_slab_length);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let n = ((*length / slab_len).floor() as usize).clamp(1, 3);
                #[allow(clippy::cast_precision_loss)]
                let t = (max_out_mass / (rho * n as f64 * slab_len * wide))
                    .min(self.slab.slab_thickness)
                    .max(0.032);
                vec![
                    Form::Block {
                        size: DVec3::new(slab_len, t, wide),
                    };
                    n
                ]
            }
            (Stock::Beam { size, .. }, Operation::Slab) => {
                let wide = size[1].max(size[2]);
                let slab_len = size[0].clamp(self.slab.min_slab_length, self.slab.max_slab_length);
                let t = (max_out_mass / (rho * slab_len * wide))
                    .min(self.slab.slab_thickness)
                    .max(0.032);
                vec![Form::Block {
                    size: DVec3::new(slab_len, t, wide),
                }]
            }
            (Stock::Beam { .. }, Operation::Hew) => unreachable!("checked in work_required"),
        };

        let pieces: Vec<Piece> = forms
            .into_iter()
            .map(|form| Piece::solid(mat, rho, form))
            .collect();
        let out_mass: f64 = pieces.iter().map(Piece::mass).sum();
        let chips_mass = (src_mass - out_mass).max(0.0);
        let grain = match tier {
            ToolTier::MetalSaw | ToolTier::PoweredSaw => 0.003,
            ToolTier::Stone | ToolTier::MetalAxe => 0.015,
        };
        let chips = (chips_mass > 0.05).then(|| Bulk {
            mass: chips_mass,
            composition: vec![(mat.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain,
            bulk_density: 0.45 * rho,
        });
        Ok(Breakdown {
            pieces,
            chips,
            work_joules,
        })
    }
}

#[cfg(test)]
#[path = "woodworking_tests.rs"]
mod tests;
