//! The `MECH` section (version 16, G3.1): the mounted mechanical primitives
//! (`crate::mech_world`): every part and belt link, each part's host, mounting and live spin
//! state, and the next ids to hand out. Without it (an earlier version, or no section) every
//! machine vanishes on load and only the abstract powerhouse of `MACH` remains. Player crank
//! engagements are input, not world state, and are not kept.

use super::SaveError;
use crate::mech_world::{BeltLink, MechKind, MechPart, MountHost};
use creeer_math::codec::{DecodeError, Reader, Writer};
use creeer_math::glam::DVec3;

/// The mechanical world of a save, as [`crate::mech_world::MechWorld::snapshot`] gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedMech {
    pub parts: Vec<MechPart>,
    pub belts: Vec<BeltLink>,
    pub next_id: u32,
    pub next_belt: u32,
    pub revision: u64,
}

impl SavedMech {
    /// Whether there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.belts.is_empty()
    }
}

fn put_vec3(w: &mut Writer, v: DVec3) {
    w.f64(v.x);
    w.f64(v.y);
    w.f64(v.z);
}

fn get_vec3(r: &mut Reader<'_>) -> Result<DVec3, DecodeError> {
    Ok(DVec3::new(r.finite()?, r.finite()?, r.finite()?))
}

fn put_kind(w: &mut Writer, kind: &MechKind) {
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
        } => {
            w.u8(4);
            w.u8(count);
            w.f64(length);
            w.f64(chord);
            w.f64(pitch);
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
        } => {
            w.u8(6);
            w.f64(lift);
            w.f64(hammer_mass);
            w.f64(arm_len);
        }
        MechKind::Saw { radius, kerf } => {
            w.u8(7);
            w.f64(radius);
            w.f64(kerf);
        }
    }
}

fn get_kind(r: &mut Reader<'_>) -> Result<MechKind, DecodeError> {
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
        4 => MechKind::Blades {
            count: r.u8()?,
            length: r.finite()?,
            chord: r.finite()?,
            pitch: r.finite()?,
        },
        5 => MechKind::Winch {
            radius: r.finite()?,
            max_rope: r.finite()?,
        },
        6 => MechKind::Cam {
            lift: r.finite()?,
            hammer_mass: r.finite()?,
            arm_len: r.finite()?,
        },
        7 => MechKind::Saw {
            radius: r.finite()?,
            kerf: r.finite()?,
        },
        _ => return Err(r.error("unknown mech kind")),
    })
}

fn put_part(w: &mut Writer, p: &MechPart) {
    w.u32(p.id);
    put_kind(w, &p.kind);
    match p.host {
        MountHost::World => w.u8(0),
        MountHost::Entity(e) => {
            w.u8(1);
            w.u32(e);
        }
    }
    w.u32(p.axle.unwrap_or(0));
    put_vec3(w, p.local_pos);
    put_vec3(w, p.local_axis);
    w.f64(p.along);
    put_vec3(w, p.world_pos);
    put_vec3(w, p.world_axis);
    for v in [
        p.angle, p.speed, p.torque, p.rope_out, p.tension, p.cam_lift,
    ] {
        w.f64(v);
    }
    w.put(&p.brake);
    w.u32(p.hooked.unwrap_or(0));
}

fn get_part(r: &mut Reader<'_>) -> Result<MechPart, DecodeError> {
    let id = r.u32()?;
    let kind = get_kind(r)?;
    let host = match r.u8()? {
        0 => MountHost::World,
        1 => MountHost::Entity(r.u32()?),
        _ => return Err(r.error("unknown mech host")),
    };
    let axle = Some(r.u32()?).filter(|&a| a != 0);
    let local_pos = get_vec3(r)?;
    let local_axis = get_vec3(r)?;
    let along = r.finite()?;
    let world_pos = get_vec3(r)?;
    let world_axis = get_vec3(r)?;
    let angle = r.finite()?;
    let speed = r.finite()?;
    let torque = r.finite()?;
    let rope_out = r.finite()?;
    let tension = r.finite()?;
    let cam_lift = r.finite()?;
    let brake = r.get()?;
    let hooked = Some(r.u32()?).filter(|&e| e != 0);
    Ok(MechPart {
        id,
        kind,
        host,
        axle,
        local_pos,
        local_axis,
        along,
        world_pos,
        world_axis,
        angle,
        speed,
        torque,
        brake,
        rope_out,
        hooked,
        tension,
        cam_lift,
    })
}

/// The mech section's bytes.
pub(super) fn mech_bytes(m: &SavedMech) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(m.parts.len() as u64);
    for p in &m.parts {
        put_part(&mut w, p);
    }
    w.varint(m.belts.len() as u64);
    for b in &m.belts {
        w.u32(b.id);
        w.u32(b.a);
        w.u32(b.b);
        w.f64(b.pretension);
        w.f64(b.mu);
        w.put(&b.slipping);
    }
    w.u32(m.next_id);
    w.u32(m.next_belt);
    w.u64(m.revision);
    w.finish()
}

/// The mech section from its bytes.
pub(super) fn mech_from(bytes: &[u8]) -> Result<SavedMech, SaveError> {
    let mut r = Reader::new(bytes);
    let parts = (0..r.count(80)?)
        .map(|_| get_part(&mut r))
        .collect::<Result<Vec<_>, DecodeError>>()?;
    let belts = (0..r.count(32)?)
        .map(|_| {
            Ok(BeltLink {
                id: r.u32()?,
                a: r.u32()?,
                b: r.u32()?,
                pretension: r.finite()?,
                mu: r.finite()?,
                slipping: r.get()?,
            })
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    let next_id = r.u32()?;
    let next_belt = r.u32()?;
    let revision = r.u64()?;
    r.end()?;
    Ok(SavedMech {
        parts,
        belts,
        next_id,
        next_belt,
        revision,
    })
}
