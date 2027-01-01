//! Standing trees as clients are told them (G1.7, ADR-0031): which are cut into, and how far,
//! and which are down (their stumps standing). The rest are as the forest grows them.

use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

/// A standing tree's cut: its id, the height of its cut (m up its stem), and whether it is down.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeCut {
    pub id: u64,
    pub z: f64,
    pub down: bool,
    /// Encoded `SolidSpec` of its stem, or of the stump (empty: as told last).
    pub solid: Vec<u8>,
    /// The cuts made into that since, in order (encoded `SolidCut`s): made again by who is told,
    /// in whose keeping there are none (ADR-0170).
    pub cuts: Vec<Vec<u8>>,
}

impl Encode for TreeCut {
    fn encode(&self, w: &mut Writer) {
        w.u64(self.id);
        w.f64(self.z);
        w.u8(u8::from(self.down));
        w.bytes_with_length(&self.solid);
        w.varint(self.cuts.len() as u64);
        for cut in &self.cuts {
            w.bytes_with_length(cut);
        }
    }
}

impl Decode for TreeCut {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let (id, z) = (r.u64()?, r.finite()?);
        let down = match r.u8()? {
            0 => false,
            1 => true,
            _ => return Err(r.error("not a flag")),
        };
        let solid = r.bytes_with_length()?.to_vec();
        let cuts = (0..r.count(1)?)
            .map(|_| Ok(r.bytes_with_length()?.to_vec()))
            .collect::<Result<_, DecodeError>>()?;
        Ok(Self {
            id,
            z,
            down,
            solid,
            cuts,
        })
    }
}
