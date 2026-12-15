//! The `MECH` section (version 16, G3.1): the mounted mechanical primitives
//! (`crate::mech_world`): every part and belt link, each part's host, mounting and live spin
//! state, and the next ids to hand out. Without it (an earlier version, or no section) every
//! machine vanishes on load and only the abstract powerhouse of `MACH` remains. Player crank
//! engagements are input, not world state, and are not kept. From version 28 each
//! `Blades` kind trails its rotor geometry (sail, float, or pocket count/volume/
//! spill): older rotors were all sails and read as such. From version 30 each
//! part trails its winch's hooked structure node and its cam's peak lift
//! (audit m4/M1): older hooks meant joint 0 and read as such, and an older
//! cam rebuilds its peak by turning.

#[path = "mech_codes.rs"]
mod codes;
#[path = "mech_rotor.rs"]
mod rotor;

use codes::{flow_code, flow_from, grip_code, grip_from};

use super::SaveError;
use crate::mech_world::{BeltLink, ElemKey, ElemState, MechKind, MechPart, MountHost};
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
    /// Per-element drivetrain state (mech #5); empty in saves written before it existed.
    pub elem_state: Vec<ElemState>,
}

impl SavedMech {
    /// Whether there is nothing to keep. Every field must appear here
    /// (`parts`, `belts`, `next_id`, `next_belt`, `revision`, `elem_state`):
    /// `Save::to_bytes` writes the `MECH` section iff this is false, so a
    /// field left out is silently dropped when it is the only thing set
    /// (audit save-net m3). A new field joins this predicate in the same
    /// commit (ADR-00XX).
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
            && self.belts.is_empty()
            && self.next_id == 0
            && self.next_belt == 0
            && self.revision == 0
            && self.elem_state.is_empty()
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

fn get_kind(r: &mut Reader<'_>, version: u32) -> Result<MechKind, DecodeError> {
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
        },
        7 => MechKind::Saw {
            radius: r.finite()?,
            kerf: r.finite()?,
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

fn put_part(w: &mut Writer, p: &MechPart) {
    w.u32(p.id);
    put_kind(w, &p.kind);
    match p.host {
        MountHost::World => w.u8(0),
        MountHost::Entity(e, node) => {
            w.u8(1);
            w.u32(e);
            w.u32(node);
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
    // Version 30 trails the hooked joint and the cam peak after the hooked
    // entity (audit m4/M1): readers of older saves default node 0 (the only
    // joint a pre-30 hook could mean) and peak 0.
    let (hooked_entity, hooked_node) = p.hooked.unwrap_or((0, 0));
    w.u32(hooked_entity);
    w.u32(hooked_node);
    w.f64(p.cam_peak);
}

fn get_part(r: &mut Reader<'_>, version: u32) -> Result<MechPart, DecodeError> {
    let id = r.u32()?;
    let kind = get_kind(r, version)?;
    // The mount node rides the host from version 25 (mech #4); older saves bolt to
    // node 0, as every mount then did. (25, not this branch's first 22/24: g3's
    // 22/23/24 saves carry the old no-node MECH record.)
    let host = match r.u8()? {
        0 => MountHost::World,
        1 => {
            let e = r.u32()?;
            let node = if version >= 25 { r.u32()? } else { 0 };
            MountHost::Entity(e, node)
        }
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
    let hooked_entity = r.u32()?;
    let (hooked_node, cam_peak) = if version >= 30 {
        (r.u32()?, r.finite()?)
    } else {
        (0, 0.0)
    };
    let hooked = (hooked_entity != 0).then_some((hooked_entity, hooked_node));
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
        cam_peak,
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
        w.f64(b.length);
    }
    w.u32(m.next_id);
    w.u32(m.next_belt);
    w.u64(m.revision);
    // Trailing element state (mech #5): tags 0..4 = shaft, gear, belt, bearing, brake,
    // with their axle/link ids. Readers of older saves find nothing trailing and keep
    // the defaults; the section version is the save's global version.
    w.varint(m.elem_state.len() as u64);
    for s in &m.elem_state {
        let (tag, a, b) = match s.key {
            ElemKey::Shaft(a, b) => (0, a, b),
            ElemKey::Gear(a, b) => (1, a, b),
            ElemKey::Belt(id) => (2, id, 0),
            ElemKey::Bearing(id) => (3, id, 0),
            ElemKey::Brake(id) => (4, id, 0),
            ElemKey::CrankSlider(a, b) => (5, a, b),
        };
        w.u8(tag);
        w.u32(a);
        w.u32(b);
        w.f64(s.twist);
        w.f64(s.carried);
        w.u8(grip_code(s.grip));
        w.u8(flow_code(s.flow));
    }
    w.finish()
}

/// The mech section from its bytes. Belt loop lengths ride each belt from version 25
/// (mech #3); older belts size themselves from the restored span in `sanitize_belts`.
pub(super) fn mech_from(bytes: &[u8], version: u32) -> Result<SavedMech, SaveError> {
    let mut r = Reader::new(bytes);
    let parts = (0..r.count(80)?)
        .map(|_| get_part(&mut r, version))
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
                length: if version >= 25 { r.finite()? } else { 0.0 },
            })
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    // Pre-25 belts carry no length: theirs is the loop the restored span fits, as linked.
    let mut belts = belts;
    if version < 25 {
        for b in &mut belts {
            let spans = |id: u32| {
                parts.iter().find(|p| p.id == id).map(|p| {
                    (
                        p.world_pos,
                        match p.kind {
                            MechKind::Pulley { radius } => radius,
                            _ => 0.0,
                        },
                    )
                })
            };
            if let (Some((pa, ra)), Some((pb, rb))) = (spans(b.a), spans(b.b)) {
                b.length = crate::mech_world::belt_loop_length((pb - pa).length(), ra, rb);
            }
        }
    }
    let next_id = r.u32()?;
    let next_belt = r.u32()?;
    let revision = r.u64()?;
    // Older saves end here; version 25 trails the element state (mech #5).
    let mut elem_state = Vec::new();
    if version >= 25 && r.remaining() > 0 {
        let n = r.count(24)?;
        for _ in 0..n {
            let tag = r.u8()?;
            let a = r.u32()?;
            let b = r.u32()?;
            let key = match tag {
                0 => ElemKey::Shaft(a, b),
                1 => ElemKey::Gear(a, b),
                2 => ElemKey::Belt(a),
                3 => ElemKey::Bearing(a),
                5 => ElemKey::CrankSlider(a, b),
                _ => ElemKey::Brake(a),
            };
            let twist = r.f64()?;
            let carried = r.f64()?;
            let grip = grip_from(r.u8()?);
            let flow = flow_from(r.u8()?);
            elem_state.push(ElemState {
                key,
                twist,
                carried,
                grip,
                flow,
            });
        }
        r.end()?;
    }
    Ok(SavedMech {
        parts,
        belts,
        next_id,
        next_belt,
        revision,
        elem_state,
    })
}
