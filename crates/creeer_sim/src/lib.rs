//! World composition: all simulation systems, simulation LOD, save/load.
//!
//! F3: a planet's terrain as the ground of the physics world, and its gravity.
//! F4: the universe: a generated solar system, vessels, and the physics bubble that moves
//! between frames (ADR-0007).
//! F6: heat in structures (`heat`): members lengthening and weakening as they warm.
//! F6: electric machines on drivetrains (`drive`): circuit and shaft solved as one.
//! F6: turbines on drivetrains (`hydro`): the water's torque on a runner every tick.

pub mod abstraction;
#[cfg(test)]
mod abstraction_tests;
pub mod aero;
#[cfg(test)]
mod aero_tests;
pub mod ageing;
pub mod bench_top;
pub mod borne;
pub mod carry;
pub mod chamber;
#[cfg(test)]
mod chamber_form_tests;
#[cfg(test)]
mod chamber_tests;
#[cfg(test)]
mod chamber_tests2;
pub mod character;
pub mod content;
#[cfg(test)]
mod content_tests;
pub mod controls;
#[cfg(test)]
mod controls_tests;
pub mod dig;
pub mod drive;
#[cfg(test)]
mod drive_tests;
pub mod electrochem;
#[cfg(test)]
mod electrochem_tests;
pub mod enclosure;
#[cfg(test)]
mod enclosure_state_tests;
#[cfg(test)]
mod enclosure_tests;
#[cfg(test)]
mod enclosure_tests2;
#[cfg(test)]
mod enclosure_tests3;
pub mod fuel;
#[cfg(test)]
mod fuel_tests;
#[cfg(test)]
mod fuel_tests2;
#[cfg(test)]
mod fuel_tests3;
pub mod hearth;
#[cfg(test)]
mod hearth_strata_tests;
#[cfg(test)]
mod hearth_strata_tests2;
#[cfg(test)]
mod hearth_tests;
#[cfg(test)]
mod hearth_tests2;
pub mod heat;
pub mod heat_state;
#[cfg(test)]
mod heat_state_collapse_tests;
#[cfg(test)]
mod heat_state_tests;
#[cfg(test)]
mod heat_tests;
#[cfg(test)]
mod hollow_tests;
pub mod hydro;
#[cfg(test)]
mod hydro_tests;
pub mod items;
#[cfg(test)]
mod joule_tests;
#[cfg(test)]
mod law2_tests;
#[cfg(test)]
mod law2_tests2;
pub mod lod;
#[cfg(test)]
mod lod_tests;
pub mod making;
pub mod mech_world;
pub mod mount;
pub mod planet;
#[cfg(test)]
mod planet_tests;
pub mod powerhouse;
pub mod reach;
pub mod save;
pub mod scatter;
pub mod sea;
pub mod solid;
pub mod start;
#[cfg(test)]
mod state_codec_tests;
#[cfg(test)]
mod station_tests;
pub mod strike;
pub mod surroundings;
#[cfg(test)]
mod surroundings_tests;
pub mod tools;
pub mod trees;
pub mod universe;
pub mod vices;
#[cfg(test)]
mod wall_damage_tests;
#[cfg(test)]
mod wall_tests;

pub use planet::{TerrainGround, planet_gravity};
pub use universe::Universe;
