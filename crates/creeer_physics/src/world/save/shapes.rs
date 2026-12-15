//! Shape and fixed-shape codecs (split from save.rs for the file-length gate):
//! geometry a step could not use is refused on decode, never stepped.

use crate::world::shape::{Shape, StaticShape};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use std::sync::Arc;

impl Encode for Shape {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Box { half } => {
                w.u8(0);
                w.put(half);
            }
            Self::Sphere { radius } => {
                w.u8(1);
                w.f64(*radius);
            }
            Self::Hull(hull) => {
                w.u8(2);
                w.put(hull.as_ref());
            }
        }
    }
}

impl Decode for Shape {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let shape = match r.u8()? {
            0 => Self::Box { half: r.get()? },
            1 => Self::Sphere {
                radius: r.finite()?,
            },
            2 => Self::Hull(Arc::new(r.get()?)),
            _ => return Err(r.error("unknown shape")),
        };
        match &shape {
            Self::Box { half } if half.min_element() <= 0.0 => Err(r.error("a box without volume")),
            Self::Sphere { radius } if *radius <= 0.0 => Err(r.error("a ball without volume")),
            _ => Ok(shape),
        }
    }
}

impl Encode for StaticShape {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Plane { normal, offset } => {
                w.u8(0);
                w.put(normal);
                w.f64(*offset);
            }
            Self::Box {
                center,
                rotation,
                half,
            } => {
                w.u8(1);
                w.put(center);
                w.put(rotation);
                w.put(half);
            }
            Self::Cylinder {
                center,
                rotation,
                radius,
                length,
            } => {
                w.u8(3);
                w.put(center);
                w.put(rotation);
                w.f64(*radius);
                w.f64(*length);
            }
        }
    }
}

impl Decode for StaticShape {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let shape = match r.u8()? {
            0 => Self::Plane {
                normal: r.get()?,
                offset: r.finite()?,
            },
            1 => Self::Box {
                center: r.get()?,
                rotation: r.get()?,
                half: r.get()?,
            },
            3 => Self::Cylinder {
                center: r.get()?,
                rotation: r.get()?,
                radius: r.finite()?,
                length: r.finite()?,
            },
            _ => return Err(r.error("unknown fixed shape")),
        };
        // As dynamic `Shape` decode: geometry a step could not use (a flat box a hull
        // would be measured against as a volume-less cuboid, a normal-less plane
        // everything falls through) is refused, never stepped.
        match &shape {
            Self::Plane { normal, .. } if (normal.length() - 1.0).abs() > 1e-6 => {
                Err(r.error("a plane without a unit normal"))
            }
            Self::Box { rotation, half, .. }
                if half.min_element() <= 0.0
                    || half.abs().max_element() > 1e18
                    || (rotation.length() - 1.0).abs() > 1e-6 =>
            {
                Err(r.error("a fixed box without volume"))
            }
            Self::Cylinder {
                rotation,
                radius,
                length,
                ..
            } if *radius <= 0.0
                || *length <= 0.0
                || *radius > 1e18
                || *length > 1e18
                || (rotation.length() - 1.0).abs() > 1e-6 =>
            {
                Err(r.error("a fixed cylinder without volume"))
            }
            _ => Ok(shape),
        }
    }
}
