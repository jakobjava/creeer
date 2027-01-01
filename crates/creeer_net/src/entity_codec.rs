//! Binary codec (`creeer_math::codec`) for [`crate::entity::Kind`].

use crate::entity::{
    Carried, Frame, GRIP_SCALE, Glow, Kind, Matter, Shape, SolidEntity, SolidPiece, Steadied,
    tenths,
};
use crate::quant::Quantised;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

impl Encode for Kind {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Body(shape, matter) => {
                encode_shape(w, shape);
                encode_matter(w, matter);
            }
            Self::Character {
                player,
                look,
                fallen,
                carries,
            } => {
                w.u8(3);
                w.put(player);
                w.put(look);
                w.u8(u8::from(*fallen));
                w.u8(carries.map_or(0, |c| match (c.one_hand, c.steadies) {
                    (false, _) => 1,
                    (true, None) => 2,
                    (true, Some(Steadied::Body(_))) => 3,
                    (true, Some(Steadied::Lying(_))) => 4,
                    (true, Some(Steadied::Held(_))) => 5,
                }));
                if let Some(c) = carries {
                    w.put(&c.load);
                    Quantised::new(c.grip, GRIP_SCALE).write(w, Quantised::default());
                    match c.steadies.filter(|_| c.one_hand) {
                        Some(Steadied::Body(thing) | Steadied::Held(thing)) => w.put(&thing),
                        Some(Steadied::Lying(thing)) => w.u64(thing),
                        None => {}
                    }
                }
            }
            Self::Segment {
                person,
                index,
                shape,
            } => {
                w.u8(5);
                w.put(person);
                w.u8(*index);
                encode_shape(w, shape);
            }
            Self::Structure(frame) => {
                w.u8(4);
                w.f64(frame.radius);
                w.put(&frame.nodes);
                w.varint(frame.members.len() as u64);
                for [a, b] in &frame.members {
                    w.varint(u64::from(*a));
                    w.varint(u64::from(*b));
                }
                for radius in &frame.radii {
                    w.varint(tenths(*radius));
                }
                crate::message::plastic::encode_boxes(w, &frame.boxes, frame.members.len());
            }
            Self::Solid(s) => {
                w.u8(7);
                w.bytes_with_length(&s.spec);
                w.u32(s.revision);
                encode_matter(w, &s.matter);
                encode_seed(w, s.foliage_seed);
                w.varint(s.pieces.len() as u64);
                for p in &s.pieces {
                    w.u32(p.id);
                    w.bytes_with_length(&p.spec);
                    w.u32(p.revision);
                    encode_seed(w, p.foliage_seed);
                    w.put(&p.local_pos);
                    w.put(&p.local_turn);
                }
                if !s.pieces.is_empty() {
                    w.put(&s.local_pos);
                }
            }
        }
    }
}

impl Decode for Kind {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let node = |r: &mut Reader<'_>, count: usize| {
            u32::try_from(r.varint()?)
                .ok()
                .filter(|&n| (n as usize) < count)
                .ok_or_else(|| r.error("member's node beyond the nodes"))
        };
        Ok(match r.u8()? {
            0 => Self::Body(Shape::Box(r.get()?), matter(r)?),
            1 => Self::Body(Shape::Sphere(r.finite()?), matter(r)?),
            2 => Self::Body(Shape::Hull(r.get()?), matter(r)?),
            3 => Self::Character {
                player: r.get()?,
                look: r.get()?,
                fallen: flag(r)?,
                carries: match r.u8()? {
                    0 => None,
                    hands @ 1..=5 => Some(Carried {
                        load: r.get()?,
                        grip: Quantised::read(r, Quantised::default())?.value(GRIP_SCALE),
                        one_hand: hands > 1,
                        steadies: match hands {
                            3 => Some(Steadied::Body(r.get()?)),
                            4 => Some(Steadied::Lying(r.u64()?)),
                            5 => Some(Steadied::Held(r.get()?)),
                            _ => None,
                        },
                    }),
                    _ => return Err(r.error("held in neither one hand nor two")),
                },
            },
            5 => Self::Segment {
                person: r.get()?,
                index: r.u8()?,
                shape: match r.u8()? {
                    0 => Shape::Box(r.get()?),
                    1 => Shape::Sphere(r.finite()?),
                    2 => Shape::Hull(r.get()?),
                    _ => return Err(r.error("unknown shape")),
                },
            },
            4 => {
                let radius = r.finite()?;
                let nodes: Vec<DVec3> = r.get()?;
                let count = r.count(2)?;
                let members = (0..count)
                    .map(|_| Ok([node(r, nodes.len())?, node(r, nodes.len())?]))
                    .collect::<Result<_, DecodeError>>()?;
                let radii = (0..count)
                    .map(|_| Ok(r.varint()? as f64 * 1e-4))
                    .collect::<Result<_, DecodeError>>()?;
                let boxes = crate::message::plastic::decode_boxes(r, count)?;
                Self::Structure(Frame {
                    nodes,
                    members,
                    radius,
                    radii,
                    boxes,
                })
            }
            7 => {
                let mut s = SolidEntity {
                    spec: r.bytes_with_length()?.to_vec(),
                    revision: r.u32()?,
                    matter: matter(r)?,
                    foliage_seed: decode_seed(r)?,
                    local_pos: DVec3::ZERO,
                    pieces: (0..r.count(10)?)
                        .map(|_| {
                            Ok(SolidPiece {
                                id: r.u32()?,
                                spec: r.bytes_with_length()?.to_vec(),
                                revision: r.u32()?,
                                foliage_seed: decode_seed(r)?,
                                local_pos: r.get()?,
                                local_turn: r.get()?,
                            })
                        })
                        .collect::<Result<_, DecodeError>>()?,
                };
                if !s.pieces.is_empty() {
                    s.local_pos = r.get()?;
                }
                Self::Solid(s)
            }
            _ => return Err(r.error("unknown kind of entity")),
        })
    }
}

fn encode_seed(w: &mut Writer, seed: Option<u64>) {
    match seed {
        Some(seed) => {
            w.u8(1);
            w.u64(seed);
        }
        None => w.u8(0),
    }
}

fn decode_seed(r: &mut Reader<'_>) -> Result<Option<u64>, DecodeError> {
    match r.u8()? {
        0 => Ok(None),
        1 => Ok(Some(r.u64()?)),
        _ => Err(r.error("foliage seed flag is not a flag")),
    }
}

fn encode_shape(w: &mut Writer, shape: &Shape) {
    match shape {
        Shape::Box(half) => {
            w.u8(0);
            w.put(half);
        }
        Shape::Sphere(radius) => {
            w.u8(1);
            w.f64(*radius);
        }
        Shape::Hull(corners) => {
            w.u8(2);
            w.put(corners);
        }
    }
}

impl Encode for Matter {
    fn encode(&self, w: &mut Writer) {
        encode_matter(w, self);
    }
}

impl Decode for Matter {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        matter(r)
    }
}

fn encode_matter(w: &mut Writer, matter: &Matter) {
    for v in [matter.mass, matter.friction, matter.restitution] {
        w.f64(v);
    }
    for v in matter.surface {
        w.f64(v);
    }
    w.u8(u8::from(matter.predicted));
    match matter.colour {
        Some([r, g, b]) => {
            w.u8(1);
            w.raw(&[r, g, b]);
        }
        None => w.u8(0),
    }
    // (0 %: it does not glow.)
    let glow = matter.glow.unwrap_or(Glow {
        kelvin: 0,
        share: 0,
    });
    w.u8(glow.share);
    if glow.share > 0 {
        w.u16(glow.kelvin);
    }
}

fn flag(r: &mut Reader<'_>) -> Result<bool, DecodeError> {
    match r.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(r.error("not a flag")),
    }
}

fn matter(r: &mut Reader<'_>) -> Result<Matter, DecodeError> {
    let (mass, friction, restitution) = (r.finite()?, r.finite()?, r.finite()?);
    let surface = [r.finite()?, r.finite()?, r.finite()?];
    let predicted = flag(r)?;
    let colour = if flag(r)? {
        let c = r.raw(3)?;
        Some([c[0], c[1], c[2]])
    } else {
        None
    };
    let glow = match r.u8()? {
        0 => None,
        share @ 1..=100 => Some(Glow {
            kelvin: r.u16()?,
            share,
        }),
        _ => return Err(r.error("glows over more than all of it")),
    };
    if mass <= 0.0 || friction < 0.0 || !(0.0..=1.0).contains(&restitution) {
        return Err(r.error("a body's matter out of range"));
    }
    Ok(Matter {
        mass,
        friction,
        restitution,
        surface,
        predicted,
        colour,
        glow,
    })
}
