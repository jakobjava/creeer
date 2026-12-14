//! The convection fluids as pack data (LAWS law 2, audit row 27): every fluid a
//! surface can convect into, loaded from `data/thermal/fluids.ron` — through
//! [`FluidTable::from_data`] for a pack stack (later packs add rows and replace
//! rows of the same id) or [`FluidTable::reference`] for the shipped text
//! compiled in (the `MaterialTable::reference` pattern). A third fluid is a new
//! row stating its kind's full data; it convects with those numbers and no code
//! change.

use crate::fluid::{FluidDef, Medium};
use creeer_data::Data;
use creeer_data::merge::ron_list;
use serde::Deserialize;
use std::sync::{Arc, OnceLock};

/// The reference data shipped with the game (the base pack's, compiled in for
/// tests, benches and world building; a test keeps the numbers whole).
const REFERENCE: &str = include_str!("../../../data/thermal/fluids.ron");

/// One row of `thermal/fluids.ron`: an id and the fluid it states.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct FluidRowDef {
    id: String,
    kind: FluidDef,
}

/// Every stated convection fluid, by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FluidTable {
    fluids: Vec<(String, Arc<FluidDef>)>,
}

impl FluidTable {
    /// Reads one pack file's rows.
    ///
    /// # Errors
    /// If it does not parse, a row is invalid ([`FluidDef::check`]), or an id
    /// repeats.
    pub fn parse(text: &str) -> Result<Self, String> {
        let rows: Vec<FluidRowDef> =
            ron::from_str(text).map_err(|e| format!("thermal fluids: {e}"))?;
        let mut table = Self::default();
        for row in rows {
            table.push(row, None)?;
        }
        Ok(table)
    }

    /// The fluids of every pack of `data` (table `thermal_fluids`,
    /// `thermal/fluids.ron`): later packs replace a row of the same id and add
    /// new ones.
    ///
    /// # Errors
    /// As [`creeer_data::Table::merge`], or if a row is invalid.
    pub fn from_data(data: &Data) -> Result<Self, String> {
        let rows = (data.table("thermal_fluids", "thermal/fluids.ron"))
            .merge_traced(ron_list::<FluidRowDef>, |r| &r.id)
            .map_err(|e| e.to_string())?;
        let mut table = Self::default();
        for (row, origin) in rows {
            table.push(row, Some(&origin))?;
        }
        Ok(table)
    }

    /// The fluids the game ships with.
    ///
    /// # Panics
    /// If the shipped data is broken (a test keeps it whole).
    pub fn reference() -> Self {
        Self::parse(REFERENCE).expect("the shipped thermal fluids parse")
    }

    /// Validates and adds one row.
    fn push(&mut self, row: FluidRowDef, origin: Option<&str>) -> Result<(), String> {
        let where_ = origin.map_or(String::new(), |o| format!("{o}: "));
        if row.id.is_empty() {
            return Err(format!("{where_}thermal fluids: a fluid states no id"));
        }
        row.kind
            .check(&row.id)
            .map_err(|e| format!("{where_}{e}"))?;
        if self.get(&row.id).is_some() {
            return Err(format!(
                "{where_}thermal fluids: fluid {:?} defined twice",
                row.id
            ));
        }
        self.fluids.push((row.id, Arc::new(row.kind)));
        Ok(())
    }

    /// The fluid definition `id`, if stated.
    pub fn get(&self, id: &str) -> Option<&FluidDef> {
        self.fluids
            .iter()
            .find(|(name, _)| name == id)
            .map(|(_, def)| def.as_ref())
    }

    /// The convectable medium `id`, if stated: the handle a convection link
    /// carries.
    pub fn medium(&self, id: &str) -> Option<Medium> {
        self.fluids
            .iter()
            .find(|(name, _)| name == id)
            .map(|(name, def)| Medium::new(name.clone(), Arc::clone(def)))
    }

    /// Every stated fluid id, in load order.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.fluids.iter().map(|(name, _)| name.as_str())
    }
}

/// The shipped medium `id`, from the reference table parsed once and kept: the
/// still-air/still-water handles shipped callers clone into their links (a
/// per-link lookup would re-parse the shipped text every time).
///
/// # Panics
/// If the shipped data states no such fluid (a test keeps it whole).
pub(crate) fn reference_medium(id: &str) -> Medium {
    static TABLE: OnceLock<FluidTable> = OnceLock::new();
    TABLE
        .get_or_init(FluidTable::reference)
        .medium(id)
        .unwrap_or_else(|| panic!("the shipped thermal fluids state no {id:?}"))
}
