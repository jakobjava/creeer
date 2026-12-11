//! Binary codec for `Bond`/`BondEnd` and `SolidSpec` (split from
//! `codec.rs` for the 400-line limit). `SolidSpec` carries stored external
//! bonds trailing since save v20 and the stem pith axis since v21; readers
//! below those (`Reader::versioned` from the SOLI section) decode the missing
//! fields empty — the one migration site. Standalone spec bytes (network,
//! protocol 44+) always carry both.

use super::bonds::{BodyId, Bond, BondEnd, NodeId};
use super::codec::SolidSpec;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

impl Encode for BodyId {
    fn encode(&self, w: &mut Writer) {
        w.u32(self.0);
    }
}

impl Decode for BodyId {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self(r.u32()?))
    }
}

impl Encode for NodeId {
    fn encode(&self, w: &mut Writer) {
        w.u32(self.0);
    }
}

impl Decode for NodeId {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self(r.u32()?))
    }
}

impl Encode for BondEnd {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Cell(c) => {
                w.u8(0);
                w.u16(*c);
            }
            Self::Body(id) => {
                w.u8(1);
                w.put(id);
            }
            Self::Ground => w.u8(2),
            Self::Node(id) => {
                w.u8(3);
                w.put(id);
            }
        }
    }
}

impl Decode for BondEnd {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(Self::Cell(r.u16()?)),
            1 => Ok(Self::Body(r.get()?)),
            2 => Ok(Self::Ground),
            3 => Ok(Self::Node(r.get()?)),
            _ => Err(r.error("unknown bond end")),
        }
    }
}

impl Encode for Bond {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.a);
        w.put(&self.b);
        w.f64(self.area);
        w.put(&self.normal);
        w.put(&self.centroid);
        w.f64(self.t_peak);
        w.f64(self.g_c);
        w.f64(self.damage);
        w.put(&self.slip);
    }
}

impl Decode for Bond {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            a: r.get()?,
            b: r.get()?,
            area: r.finite()?,
            normal: r.get()?,
            centroid: r.get()?,
            t_peak: r.finite()?,
            g_c: r.finite()?,
            damage: r.finite()?,
            slip: r.get::<DVec3>()?,
        })
    }
}

impl Encode for SolidSpec {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.shape);
        w.bytes_with_length(self.material.as_bytes());
        w.f64(self.density);
        match self.grain {
            Some(g) => {
                w.u8(1);
                w.put(&g);
            }
            None => w.u8(0),
        }
        w.u32(self.revision);
        w.varint(self.external.len() as u64);
        for bond in &self.external {
            w.put(bond);
        }
        w.put(&self.pith);
    }
}

impl Decode for SolidSpec {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let shape = r.get()?;
        let bytes = r.bytes_with_length()?;
        let material = String::from_utf8(bytes.to_vec()).map_err(|_| r.error("bad utf8"))?;
        let density = r.finite()?;
        let grain = match r.u8()? {
            0 => None,
            1 => Some(r.get()?),
            _ => return Err(r.error("bad grain flag")),
        };
        let revision = r.u32()?;
        // Save v20+: trailing external bonds. Older SOLI bytes (versioned
        // readers below 20) stored none — empty then, never misread.
        let external = if r.version() >= 20 {
            (0..r.count(16)?)
                .map(|_| r.get())
                .collect::<Result<Vec<_>, DecodeError>>()?
        } else {
            Vec::new()
        };
        // Save v21+: trailing pith axis. Older SOLI bytes stored none.
        let pith = if r.version() >= 21 {
            r.get()?
        } else {
            Vec::new()
        };
        Ok(Self {
            shape,
            material,
            density,
            grain,
            revision,
            external,
            pith,
        })
    }
}
