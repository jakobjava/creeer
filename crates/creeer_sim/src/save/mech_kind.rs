//! Mech-kind records for the `MECH` section (split from `mech.rs` for the
//! 400-line rule; version 36 trails each Saw's pitch + head id and each
//! Cam's head id -- see `mech.rs`).

use super::rotor;
use crate::mech_world::MechKind;
use creeer_math::codec::{DecodeError, Reader, Writer};

pub(super) fn put_kind(w: &mut Writer, kind: &MechKind) {
    match *kind {
        MechKind::Axle { radius, length } => {
            w.u8(0);
            w.f64(radius);
            w.f64(length);
        }
        MechKind::Gear { radius, teeth } => {
            w.u8(1);
            w.f64(radius);
            w.u16(teeth);
        }
        MechKind::Pulley { radius } => {
            w.u8(2);
            w.f64(radius);
        }
        MechKind::Crank { arm_radius } => {
            w.u8(3);
            w.f64(arm_radius);
        }
        MechKind::Blades {
            count,
            length,
            chord,
            pitch,
            rotor,
        } => {
            w.u8(4);
            w.u8(count);
            w.f64(length);
            w.f64(chord);
            w.f64(pitch);
            rotor::put(w, rotor);
        }
        MechKind::Winch { radius, max_rope } => {
            w.u8(5);
            w.f64(radius);
            w.f64(max_rope);
        }
        MechKind::Cam {
            lift,
            hammer_mass,
            arm_len,
            head_material: ref head_material,
        } => {
            w.u8(6);
            w.f64(lift);
            w.f64(hammer_mass);
            w.f64(arm_len);
            w.put(head_material);
        }
        MechKind::Saw {
            radius,
            kerf,
            pitch,
            head_material: ref head_material,
        } => {
            w.u8(7);
            w.f64(radius);
            w.f64(kerf);
            w.f64(pitch);
            w.put(head_material);
        }
        MechKind::CrankPin { offset } => {
            w.u8(8);
            w.f64(offset);
        }
        MechKind::Slider { mass, pitman_len } => {
            w.u8(9);
            w.f64(mass);
            w.f64(pitman_len);
        }
    }
}

pub(super) fn get_kind(r: &mut Reader<'_>, version: u32) -> Result<MechKind, DecodeError> {
    // Pre-36 heads were catalogue hardened steel, named in this one
    // migration place (LAWS 12) with the steel they were made of.
    let head = |r: &mut Reader<'_>| -> Result<String, DecodeError> {
        if version >= 36 {
            r.get()
        } else {
            Ok("steel_hardened".to_owned())
        }
    };
    Ok(match r.u8()? {
        0 => MechKind::Axle {
            radius: r.finite()?,
            length: r.finite()?,
        },
        1 => MechKind::Gear {
            radius: r.finite()?,
            teeth: r.u16()?,
        },
        2 => MechKind::Pulley {
            radius: r.finite()?,
        },
        3 => MechKind::Crank {
            arm_radius: r.finite()?,
        },
        4 => {
            let count = r.u8()?;
            let length = r.finite()?;
            let chord = r.finite()?;
            let pitch = r.finite()?;
            let rotor = rotor::get(r, version)?;
            MechKind::Blades {
                count,
                length,
                chord,
                pitch,
                rotor,
            }
        }
        5 => MechKind::Winch {
            radius: r.finite()?,
            max_rope: r.finite()?,
        },
        6 => MechKind::Cam {
            lift: r.finite()?,
            hammer_mass: r.finite()?,
            arm_len: r.finite()?,
            head_material: head(r)?,
        },
        7 => MechKind::Saw {
            radius: r.finite()?,
            kerf: r.finite()?,
            // Pre-36 pitch: the reference (factor 1, pitch-blind sizing).
            pitch: if version >= 36 { r.finite()? } else { 0.008 },
            head_material: head(r)?,
        },
        8 => MechKind::CrankPin {
            offset: r.finite()?,
        },
        9 => MechKind::Slider {
            mass: r.finite()?,
            pitman_len: r.finite()?,
        },
        _ => return Err(r.error("unknown mech kind")),
    })
}
