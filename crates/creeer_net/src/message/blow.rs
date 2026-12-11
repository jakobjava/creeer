//! What a blow landed on when it is no entity a client can sound by its kind: a standing
//! tree's stem, struck where it stands — its wood, the stem about the blow (`a` to `b`, m)
//! and its radius there (m), as a member rings. And why a command was refused, as a kind:
//! a refused strike stops its drawn swing short on the kind, never on the reason's wording.

use super::{read_text, text};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// The member a blow landed on (its material's name in the packs, its ends and radius, m).
#[derive(Clone, Debug, PartialEq)]
pub struct StruckMember {
    pub material: String,
    pub a: DVec3,
    pub b: DVec3,
    pub radius: f64,
}

impl Encode for StruckMember {
    fn encode(&self, w: &mut Writer) {
        text(w, &self.material);
        w.put(&self.a);
        w.put(&self.b);
        w.f64(self.radius);
    }
}

impl Decode for StruckMember {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            material: read_text(r)?,
            a: r.get()?,
            b: r.get()?,
            radius: r.finite()?,
        })
    }
}

/// Why a command was refused, as the client acts on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    /// An ordinary refusal.
    Other,
    /// A refused strike: its drawn swing stops short (it will never land).
    StrikeStopped,
    /// A strike refused because a swing is already under way: that swing stands.
    StillSwinging,
}

impl Encode for RefusalKind {
    fn encode(&self, w: &mut Writer) {
        w.u8(match self {
            Self::Other => 0,
            Self::StrikeStopped => 1,
            Self::StillSwinging => 2,
        });
    }
}

impl Decode for RefusalKind {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Self::Other,
            1 => Self::StrikeStopped,
            2 => Self::StillSwinging,
            _ => return Err(r.error("unknown refusal kind")),
        })
    }
}
