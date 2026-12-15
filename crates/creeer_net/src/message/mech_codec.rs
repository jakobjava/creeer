//! Binary codec for [`super::MechSpec`], [`super::MechCommand`], and [`super::MechNetState`].

use super::{MechBeltView, MechCommand, MechNetState, MechPartView, MechPitmanView, MechSpec};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

fn put_f64s(w: &mut Writer, xs: &[f64]) {
    for &x in xs {
        w.f64(x);
    }
}

impl Encode for MechSpec {
    fn encode(&self, w: &mut Writer) {
        match *self {
            Self::Axle { radius, length } => {
                w.u8(0);
                put_f64s(w, &[radius, length]);
            }
            Self::Gear { radius, teeth } => {
                w.u8(1);
                w.f64(radius);
                w.u16(teeth);
            }
            Self::Pulley { radius } => {
                w.u8(2);
                w.f64(radius);
            }
            Self::Crank { arm_radius } => {
                w.u8(3);
                w.f64(arm_radius);
            }
            Self::Blades {
                count,
                length,
                chord,
                pitch,
            } => {
                w.u8(4);
                w.u8(count);
                put_f64s(w, &[length, chord, pitch]);
            }
            Self::Winch { radius, max_rope } => {
                w.u8(5);
                put_f64s(w, &[radius, max_rope]);
            }
            Self::Cam {
                lift,
                hammer_mass,
                arm_len,
                head_material: ref head_material,
            } => {
                w.u8(6);
                put_f64s(w, &[lift, hammer_mass, arm_len]);
                w.put(head_material);
            }
            Self::Saw {
                radius,
                kerf,
                pitch,
                head_material: ref head_material,
            } => {
                w.u8(7);
                put_f64s(w, &[radius, kerf, pitch]);
                w.put(head_material);
            }
            Self::CrankPin { offset } => {
                w.u8(8);
                w.f64(offset);
            }
            Self::Slider { mass, pitman_len } => {
                w.u8(9);
                put_f64s(w, &[mass, pitman_len]);
            }
        }
    }
}

impl Decode for MechSpec {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Self::Axle {
                radius: r.finite()?,
                length: r.finite()?,
            },
            1 => Self::Gear {
                radius: r.finite()?,
                teeth: r.u16()?,
            },
            2 => Self::Pulley {
                radius: r.finite()?,
            },
            3 => Self::Crank {
                arm_radius: r.finite()?,
            },
            4 => Self::Blades {
                count: r.u8()?,
                length: r.finite()?,
                chord: r.finite()?,
                pitch: r.finite()?,
            },
            5 => Self::Winch {
                radius: r.finite()?,
                max_rope: r.finite()?,
            },
            6 => Self::Cam {
                lift: r.finite()?,
                hammer_mass: r.finite()?,
                arm_len: r.finite()?,
                head_material: r.get()?,
            },
            7 => Self::Saw {
                radius: r.finite()?,
                kerf: r.finite()?,
                pitch: r.finite()?,
                head_material: r.get()?,
            },
            8 => Self::CrankPin {
                offset: r.finite()?,
            },
            9 => Self::Slider {
                mass: r.finite()?,
                pitman_len: r.finite()?,
            },
            _ => return Err(r.error("unknown mech spec")),
        })
    }
}

impl Encode for MechCommand {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::MountAxle {
                host,
                at,
                axis,
                radius,
                length,
            } => {
                w.u8(0);
                w.put(host);
                w.put(at);
                w.put(axis);
                put_f64s(w, &[*radius, *length]);
            }
            Self::Attach { axle, spec, along } => {
                w.u8(1);
                w.u32(*axle);
                w.put(spec);
                w.f64(*along);
            }
            Self::LinkBelt { a, b, pretension } => {
                w.u8(2);
                w.u32(*a);
                w.u32(*b);
                w.f64(*pretension);
            }
            Self::HookWinch { winch, target } => {
                w.u8(3);
                w.u32(*winch);
                w.put(target);
            }
            Self::Crank { crank, dir } => {
                w.u8(4);
                w.u32(*crank);
                w.u8((*dir).to_ne_bytes()[0]);
            }
            Self::ToggleBrake(id) => {
                w.u8(5);
                w.u32(*id);
            }
            Self::Remove { id, is_belt } => {
                w.u8(6);
                w.u32(*id);
                w.put(is_belt);
            }
            Self::SetWind(wind) => {
                w.u8(7);
                w.put(wind);
            }
            Self::MountSlider {
                host,
                at,
                axis,
                mass,
                pitman_len,
            } => {
                w.u8(8);
                w.put(host);
                w.put(at);
                w.put(axis);
                put_f64s(w, &[*mass, *pitman_len]);
            }
            Self::MountMeasuredGear { axle, solid, along } => {
                w.u8(9);
                w.u32(*axle);
                w.put(solid);
                w.f64(*along);
            }
        }
    }
}

impl Decode for MechCommand {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Self::MountAxle {
                host: r.get()?,
                at: r.get()?,
                axis: r.get()?,
                radius: r.finite()?,
                length: r.finite()?,
            },
            1 => Self::Attach {
                axle: r.u32()?,
                spec: r.get()?,
                along: r.finite()?,
            },
            2 => Self::LinkBelt {
                a: r.u32()?,
                b: r.u32()?,
                pretension: r.finite()?,
            },
            3 => Self::HookWinch {
                winch: r.u32()?,
                target: r.get()?,
            },
            4 => Self::Crank {
                crank: r.u32()?,
                dir: i8::from_ne_bytes([r.u8()?]),
            },
            5 => Self::ToggleBrake(r.u32()?),
            6 => Self::Remove {
                id: r.u32()?,
                is_belt: r.get()?,
            },
            7 => Self::SetWind(r.get()?),
            8 => Self::MountSlider {
                host: r.get()?,
                at: r.get()?,
                axis: r.get()?,
                mass: r.finite()?,
                pitman_len: r.finite()?,
            },
            9 => Self::MountMeasuredGear {
                axle: r.u32()?,
                solid: r.get()?,
                along: r.finite()?,
            },
            _ => return Err(r.error("unknown mech command")),
        })
    }
}

impl Encode for MechPartView {
    fn encode(&self, w: &mut Writer) {
        w.u32(self.id);
        w.put(&self.spec);
        w.u32(self.axle.unwrap_or(0));
        w.put(&self.pos);
        w.put(&self.axis);
        put_f64s(
            w,
            &[
                self.angle,
                self.speed,
                self.torque,
                self.rope_out,
                self.tension,
                self.cam_lift,
            ],
        );
        w.put(&self.brake);
        w.put(&self.hooked);
        w.put(&self.measured_solid);
    }
}

impl Decode for MechPartView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let id = r.u32()?;
        let spec = r.get()?;
        let axle = Some(r.u32()?).filter(|&a| a != 0);
        Ok(Self {
            id,
            spec,
            axle,
            pos: r.get()?,
            axis: r.get()?,
            angle: r.finite()?,
            speed: r.finite()?,
            torque: r.finite()?,
            rope_out: r.finite()?,
            tension: r.finite()?,
            cam_lift: r.finite()?,
            brake: r.get()?,
            hooked: r.get()?,
            measured_solid: r.get()?,
        })
    }
}

impl Encode for MechBeltView {
    fn encode(&self, w: &mut Writer) {
        for id in [self.id, self.a, self.b] {
            w.u32(id);
        }
        w.put(&self.a_pos);
        w.put(&self.b_pos);
        put_f64s(w, &[self.a_radius, self.b_radius]);
        w.put(&self.axis);
        w.put(&self.slipping);
    }
}

impl Decode for MechBeltView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            id: r.u32()?,
            a: r.u32()?,
            b: r.u32()?,
            a_pos: r.get()?,
            b_pos: r.get()?,
            a_radius: r.finite()?,
            b_radius: r.finite()?,
            axis: r.get()?,
            slipping: r.get()?,
        })
    }
}

impl Encode for MechPitmanView {
    fn encode(&self, w: &mut Writer) {
        w.u32(self.pin);
        w.u32(self.slider);
    }
}

impl Decode for MechPitmanView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            pin: r.u32()?,
            slider: r.u32()?,
        })
    }
}

impl Encode for MechNetState {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.parts);
        w.put(&self.belts);
        w.put(&self.wind);
        w.put(&self.pitmans);
    }
}

impl Decode for MechNetState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            parts: r.get()?,
            belts: r.get()?,
            wind: r.get()?,
            pitmans: r.get()?,
        })
    }
}
