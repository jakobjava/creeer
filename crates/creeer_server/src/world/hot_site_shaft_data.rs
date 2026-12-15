//! Bloomery shaft pack parameters (G3.2 S4, ADR-0056 addendum):
//! `data/shaft.ron` — the plug-flow descent rate (kg/s of solid
//! charge moving down one node interface) and the as-drawn bloom
//! porosity (bulk-density deficit). Loaded once per world at
//! construction and cached like the reduction table (fix round 1
//! B1 precedent); the step path only reads the cached outcome.

use creeer_data::Data;
use creeer_data::merge::{Step, ron_list};
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

const MASS_RATE: Dimension = Dimension::MASS.div(Dimension::TIME);

/// The shaft parameters the step reads.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ShaftParams {
    /// Descent rate (kg/s) at each node interface (whole charge,
    /// plug flow — the stated v1 approximation).
    pub(super) descent_kg_s: f64,
    /// As-drawn bloom porosity (0..0.9): bulk density deficit
    /// against the solid constituents' densities.
    pub(super) bloom_porosity: f64,
    /// Material row the slag pool's constituent names (its melting
    /// interval reads the pool's phase).
    pub(super) slag_row: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShaftDef {
    descent_rate: String,
    bloom_porosity: f64,
    slag_row: String,
}

impl ShaftDef {
    fn build(self) -> Result<ShaftParams, String> {
        let descent_kg_s =
            parse_as(&self.descent_rate, MASS_RATE).map_err(|e| format!("shaft: {e}"))?;
        if !(descent_kg_s > 0.0 && descent_kg_s.is_finite()) {
            return Err(format!(
                "shaft: descent_rate {} must be positive",
                self.descent_rate
            ));
        }
        if self.slag_row.is_empty() {
            return Err("shaft: slag_row must name a material row".to_string());
        }
        if !(self.bloom_porosity >= 0.0 && self.bloom_porosity < 0.9) {
            return Err(format!(
                "shaft: bloom_porosity {} must lie in [0, 0.9)",
                self.bloom_porosity
            ));
        }
        Ok(ShaftParams {
            descent_kg_s,
            bloom_porosity: self.bloom_porosity,
            slag_row: self.slag_row,
        })
    }
}

impl ShaftParams {
    /// Parses one pack file's parameters. Test-facing (the
    /// made-up-data arm).
    ///
    /// # Errors
    /// If the file does not parse or a value is out of range.
    #[allow(dead_code)]
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let defs: Vec<ShaftDef> = ron_list(text).map_err(|e| format!("shaft: {e}"))?;
        match defs.len() {
            1 => defs.into_iter().next().expect("counted").build(),
            n => Err(format!("shaft: expected one parameter set, found {n}")),
        }
    }

    /// The parameters of every pack of `data` (table `shaft`,
    /// `shaft.ron`): a later pack's file replaces the whole set.
    ///
    /// # Errors
    /// As [`Self::parse`], or if no pack states the table.
    /// Validates against the material rows (R5): the slag row the
    /// pool phase reads must exist and carry a melting interval —
    /// a row without one refuses loud here instead of the pool
    /// silently reading solid forever.
    ///
    /// # Errors
    /// If the slag row is missing or has no melting interval.
    pub(super) fn validate(
        &self,
        materials: &creeer_materials::MaterialTable,
    ) -> Result<(), String> {
        let row = materials
            .get(&self.slag_row)
            .ok_or_else(|| format!("shaft: slag_row {:?} names no material row", self.slag_row))?;
        if row.melting.is_none() {
            return Err(format!(
                "shaft: slag_row {:?} carries no melting interval;                  the slag pool phase would silently default to solid",
                self.slag_row
            ));
        }
        Ok(())
    }

    /// As [`Self::from_data`], validated against the material rows.
    ///
    /// # Errors
    /// As [`Self::from_data`] or [`Self::validate`].
    pub(super) fn from_data_with_materials(
        data: &Data,
        materials: &creeer_materials::MaterialTable,
    ) -> Result<Self, String> {
        let params = Self::from_data(data)?;
        params.validate(materials)?;
        Ok(params)
    }

    pub(super) fn from_data(data: &Data) -> Result<Self, String> {
        let mut found: Option<Self> = None;
        for step in &data.table("shaft", "shaft.ron").steps {
            if let Step::File { pack, path, text } = step {
                let origin = format!("{pack}: {path}");
                found = Some(Self::parse(text).map_err(|e| format!("{origin}: {e}"))?);
            }
        }
        found.ok_or_else(|| "shaft: no pack states shaft.ron".to_string())
    }
}
