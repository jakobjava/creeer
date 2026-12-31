//! What flies and falls and is no body (sparks, a stream of something molten): told to be seen.

use crate::entity::EntityId;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// A burst of sparks: where (m), the struck surface's outward normal, its heat (J).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub at: DVec3,
    pub normal: DVec3,
    pub energy_j: f64,
}

/// Something molten running out of a vessel now (ADR-0168).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pouring {
    pub out_of: EntityId,
    /// Where it leaves (m), how it moves there (m/s), and where it lands (m).
    pub from: DVec3,
    pub velocity: DVec3,
    pub to: DVec3,
    /// How much (m³/s), how hot (K), and its colour cold.
    pub m3_s: f64,
    pub kelvin: f64,
    pub colour: [u8; 3],
    /// How wide the puddle it makes is by now, about its middle (m); 0 if it runs into a vessel.
    pub puddle: f64,
}

impl Encode for Burst {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.at);
        w.put(&self.normal);
        w.f64(self.energy_j);
    }
}

impl Decode for Burst {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            at: r.get()?,
            normal: r.get()?,
            energy_j: r.finite()?,
        })
    }
}

impl Encode for Pouring {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.out_of);
        w.put(&self.from);
        w.put(&self.velocity);
        w.put(&self.to);
        w.f64(self.m3_s);
        w.f64(self.kelvin);
        w.raw(&self.colour);
        w.f64(self.puddle);
    }
}

impl Decode for Pouring {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            out_of: r.get()?,
            from: r.get()?,
            velocity: r.get()?,
            to: r.get()?,
            m3_s: r.finite()?,
            kelvin: r.finite()?,
            colour: [r.u8()?, r.u8()?, r.u8()?],
            puddle: r.finite()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{ServerMessage, from_bytes, to_bytes};

    #[test]
    fn a_stream_comes_as_it_was_told() {
        let told = ServerMessage::Pouring(Pouring {
            out_of: EntityId(7),
            from: DVec3::new(6_371_000.25, 1.5, -3.75),
            velocity: DVec3::new(0.0, 0.1, 0.2),
            to: DVec3::new(6_371_000.05, 1.5, -3.75),
            m3_s: 1.2e-5,
            kelvin: 540.0,
            colour: [200, 201, 202],
            puddle: 0.03,
        });
        let bytes = to_bytes(&told);
        assert_eq!(from_bytes::<ServerMessage>(&bytes).expect("told"), told);
        assert!(from_bytes::<ServerMessage>(&bytes[..bytes.len() - 1]).is_err());
    }
}
