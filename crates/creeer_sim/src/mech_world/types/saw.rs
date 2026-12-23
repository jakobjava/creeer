//! What a turning blade and the matter on it do to each other in one step (ADR-0126; split
//! from `types.rs` for the 400-line gate).

use super::MechId;

/// The drag of matter pressed on a blade, as the last step's contact had it: the provider
/// measures the press, the blade's shaft feels it as dry friction (it slows the shaft and holds
/// it still, and never turns it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SawDrag {
    pub saw_id: MechId,
    pub entity: u32,
    /// Friction torque on the shaft (N·m, at least nought).
    pub torque: f64,
}

/// The work a blade does in one step on matter pressed on it: the drag's torque times the
/// shaft's speed as solved with it. Every joule of it left the shaft; the server turns it into
/// a toothed contact. How deep the blade has cut is read from the body's own shape, never
/// accumulated here. The blade's pose is the part's own, so no position rides along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SawHit {
    pub saw_id: MechId,
    pub entity: u32,
    /// Blade power absorbed by this contact this tick (W).
    pub power_w: f64,
}
