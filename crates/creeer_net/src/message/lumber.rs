//! Primary lumber breakdown operations over the wire (G3.1 Phase 4).

use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

/// Primary lumber breakdown operation (G3.1 Phase 4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LumberOp {
    /// Split (rive) along grain with stone/axe or rip-saw into planks.
    #[default]
    Rive,
    /// Hew a debarked log into a square structural beam.
    Hew,
    /// Shave a debarked log or pole into a true cylindrical shaft/axle.
    Shave,
    /// Cut thick cog-slab blanks for the carving jig.
    Slab,
}

impl LumberOp {
    pub const ALL: [Self; 4] = [Self::Rive, Self::Hew, Self::Shave, Self::Slab];

    pub const fn next(self) -> Self {
        match self {
            Self::Rive => Self::Hew,
            Self::Hew => Self::Shave,
            Self::Shave => Self::Slab,
            Self::Slab => Self::Rive,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rive => "Rive Planks",
            Self::Hew => "Hew Square Beam",
            Self::Shave => "Shave Round Shaft",
            Self::Slab => "Cut Cog Slab",
        }
    }
}

impl Encode for LumberOp {
    fn encode(&self, w: &mut Writer) {
        w.u8(match self {
            Self::Rive => 0,
            Self::Hew => 1,
            Self::Shave => 2,
            Self::Slab => 3,
        });
    }
}

impl Decode for LumberOp {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Self::Rive,
            1 => Self::Hew,
            2 => Self::Shave,
            3 => Self::Slab,
            _ => return Err(r.error("unknown lumber op")),
        })
    }
}
