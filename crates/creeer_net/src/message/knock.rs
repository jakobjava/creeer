//! What is in hand knocked or pushed against something (ADR-0154): the hand's own motion, told as
//! it meets it.

use super::Target;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// The side of what is in hand met `target`, going its `way` (unit, the world's) at `speed` (m/s;
/// 0: it was there), its length `along`, and pushes it there with `force` (N).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knock {
    pub target: Target,
    pub way: DVec3,
    pub along: DVec3,
    pub speed: f64,
    pub force: f64,
}

impl Encode for Knock {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.target);
        w.put(&self.way);
        w.put(&self.along);
        w.f64(self.speed);
        w.f64(self.force);
    }
}

impl Decode for Knock {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            target: r.get()?,
            way: r.get()?,
            along: r.get()?,
            speed: r.finite()?,
            force: r.finite()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Command;

    #[test]
    fn a_knock_comes_back_as_it_was_told() {
        let told = Command::Knock(Knock {
            target: Target {
                body: None,
                at: DVec3::new(1.0, 2.0, 3.0),
                seen: 3.5,
            },
            way: DVec3::X,
            along: DVec3::Z,
            speed: 1.5,
            force: 20.0,
        });
        let mut w = Writer::new();
        w.put(&told);
        let bytes = w.finish();
        let mut r = Reader::new(&bytes);
        assert_eq!(r.get::<Command>().expect("decodes"), told);
        assert!(
            Reader::new(&bytes[..bytes.len() - 1])
                .get::<Command>()
                .is_err()
        );
    }
}
