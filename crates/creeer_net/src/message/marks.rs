//! What is new of the lines drawn on a solid (ADR-0134), told by itself. (Told with the whole
//! solid, a line came the later the more had been drawn on it: 200 short ones, and it was a
//! quarter of a second behind the point; 2026-12-25.)

use crate::entity::EntityId;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

/// The marks of solid `entity` (or of a piece of one) at shape `revision`, from its `from`th on:
/// `marks`, as `creeer_sim::solid` writes a list of them, stand in place of all it had from there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marks {
    pub entity: EntityId,
    pub revision: u32,
    pub from: u16,
    pub marks: Vec<u8>,
}

impl Encode for Marks {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.entity);
        w.u32(self.revision);
        w.u16(self.from);
        w.bytes_with_length(&self.marks);
    }
}

impl Decode for Marks {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            entity: r.get()?,
            revision: r.u32()?,
            from: r.u16()?,
            marks: r.bytes_with_length()?.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{ServerMessage, from_bytes, to_bytes};

    #[test]
    fn they_come_as_they_were_told() {
        let marks = ServerMessage::Marks(Marks {
            entity: EntityId(2),
            revision: 3,
            from: 700,
            marks: vec![7; 53],
        });
        let bytes = to_bytes(&marks);
        assert_eq!(from_bytes::<ServerMessage>(&bytes).expect("told"), marks);
        assert!(from_bytes::<ServerMessage>(&bytes[..bytes.len() - 1]).is_err());
    }
}
