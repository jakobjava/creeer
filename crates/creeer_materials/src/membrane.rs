//! Membrane (bag) data (G3.2 step 5, research section 6.1): a hide or canvas
//! skin stitched into a bag leaks air along its seams. The row carries the
//! seam leak conductance per metre of seam (m3/(s Pa m), laminar: volume
//! flow per unit pressure difference per metre); a chamber built from the
//! skin multiplies it by the measured seam length of the actual bag. Pack
//! data only (LAWS law 2), refused when broken at load like every other
//! block (`Reaction::check` precedent).

use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

/// How much air a stitched skin leaks along its seams.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Membrane {
    /// Seam leak conductance per metre of seam (m3/(s Pa m)): at a pressure
    /// difference `dp` across a seam of length `L` the leak flow is
    /// `seam_conductance_per_m * L * dp` (m3/s, signed with `dp`).
    pub seam_conductance_per_m: f64,
}

const CONDUCTANCE_PER_M: Dimension = Dimension::VOLUME.div(
    Dimension::TIME
        .mul(Dimension::PRESSURE)
        .mul(Dimension::LENGTH),
);

/// The most a stitched seam may leak per metre (m3/(s Pa m)): at 1 kPa a
/// metre of seam at this ceiling passes 0.1 m3/s, a grossly open seam;
/// the ceiling admits a worn bag (rows state sound leather, ~1e-7) with
/// room to spare and still refuses a mis-scaled value posing as one.
const MAX_PER_M: f64 = 1e-4;

impl Membrane {
    /// Finite and inside the band above (the validator's membrane half).
    pub(crate) fn check(&self) -> Result<(), String> {
        let g = self.seam_conductance_per_m;
        if !(g > 0.0 && g <= MAX_PER_M && g.is_finite()) {
            return Err(format!(
                "membrane: seam conductance {g} m3/(s Pa m) outside (0, {MAX_PER_M}]"
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MembraneDef {
    seam_conductance_per_m: String,
}

impl MembraneDef {
    pub(crate) fn build(self) -> Result<Membrane, String> {
        Ok(Membrane {
            seam_conductance_per_m: parse_as(&self.seam_conductance_per_m, CONDUCTANCE_PER_M)
                .map_err(|e| format!("{}: {e}", self.seam_conductance_per_m))?,
        })
    }
}
