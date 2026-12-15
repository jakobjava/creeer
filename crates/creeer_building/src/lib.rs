//! Building (G2, `docs/milestones/done/g2-plan.md`): the fasteners that join parts and the joint laws they make
//! (ADR-0033). Parts become members of one structure where they are fastened.

pub mod assembly;
#[cfg(test)]
mod assembly_tests;
#[cfg(test)]
mod audit_fix_tests;
pub mod bench;
pub mod draft;
mod draft_cross;
mod draft_starters;
#[cfg(test)]
mod draft_tests;
#[cfg(test)]
mod draft_tests2;
mod draft_validate;
#[cfg(test)]
mod faces_tests;
pub mod fasteners;
pub mod hammering;
pub mod law;
pub mod paper_sheet;
pub mod radial_pattern;
#[cfg(test)]
mod self_contact_tests;
pub mod soil;
#[cfg(test)]
mod soil_tests;
#[cfg(test)]
mod tests;
