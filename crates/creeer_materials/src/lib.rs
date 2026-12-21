//! Species database, mixtures, material properties and microstructure.
//!
//! - F3: the chemical elements and formulas (for the minerals of the planet's geology).
//! - F6: engineering materials with their properties against temperature
//!   ([`engineering`], `data/materials/`); species, mixtures and reactions follow (F6.5).

pub mod alloy;
pub mod curve;
pub mod elements;
pub mod engineering;
pub mod formula;
pub mod friction;
#[cfg(test)]
mod friction_spark_tests;
#[cfg(test)]
mod kin_gate_tests;
pub mod law;
#[cfg(test)]
mod material_tests;
pub mod membrane;
#[cfg(test)]
mod membrane_tests;
pub mod reaction;
#[cfg(test)]
mod reaction_tests;
pub mod species;
#[cfg(test)]
mod species_tests;
pub mod table;
#[cfg(test)]
mod tests;

pub use alloy::{AlloyTable, HotEntry, HotWork};
pub use curve::Curve;
pub use engineering::{Kind, Material, Melting, RateLaw, Structural};
pub use formula::{Formula, FormulaError};
pub use friction::FrictionTable;
pub use law::{MatterLaw, RockLaw};
pub use membrane::Membrane;
pub use reaction::{Elements, Reaction, Refractory, Volatiles};
pub use table::MaterialTable;
