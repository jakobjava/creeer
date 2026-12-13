//! Rotor geometry in the `MECH` section (save v27, g3-rotor-flow): sail,
//! float, or pocket count/volume/spill trailing each `Blades` kind. Split
//! from `mech.rs` by the 400-line rule.

use crate::mech_world::RotorGeom;
use creeer_math::codec::{DecodeError, Reader, Writer};

pub(super) fn put(w: &mut Writer, rotor: RotorGeom) {
    match rotor {
        RotorGeom::Sail => w.u8(0),
        RotorGeom::Float => w.u8(1),
        RotorGeom::Pocket {
            pockets,
            pocket_volume,
            spill_angle,
        } => {
            w.u8(2);
            w.u16(pockets);
            w.f64(pocket_volume);
            w.f64(spill_angle);
        }
    }
}

pub(super) fn get(r: &mut Reader<'_>, version: u32) -> Result<RotorGeom, DecodeError> {
    // Rotor geometry trails from version 27; older rotors were sails.
    if version < 27 {
        return Ok(RotorGeom::Sail);
    }
    Ok(match r.u8()? {
        0 => RotorGeom::Sail,
        1 => RotorGeom::Float,
        2 => RotorGeom::Pocket {
            pockets: r.u16()?,
            pocket_volume: r.finite()?,
            spill_angle: r.finite()?,
        },
        _ => return Err(r.error("unknown rotor geometry")),
    })
}
