//! [`SolidSpec`]'s spec extraction and binary codec (split from `codec.rs` for the
//! 400-line limit): the current shape, material, density, grain, revision and pith axis.

use super::codec::SolidSpec;
use super::{Shape, SolidBase, SolidBody};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

impl SolidBody {
    /// Extracts this solid's current-shape specification.
    pub fn spec(&self) -> SolidSpec {
        SolidSpec {
            shape: self.shape.clone(),
            material: self.material.clone(),
            density: self.density,
            grain: self.grain,
            revision: self.revision,
            pith: self.pith.clone(),
        }
    }

    /// Reconstructs a solid from its current-shape specification.
    pub fn from_spec(spec: SolidSpec) -> Self {
        let mut solid = Self {
            shape: spec.shape,
            material: spec.material,
            density: spec.density,
            grain: spec.grain,
            revision: spec.revision,
            cache: std::cell::RefCell::new(None),
            pith: spec.pith,
        };
        // A pre-pith payload (a v18 save) carries no axis: derive a recipe stem's from
        // its rings (the grown eccentricity is lost on those saves only).
        if solid.pith.is_empty()
            && let Shape::Recipe(SolidBase::CurvedStem { rings, .. }) = &solid.shape
        {
            solid.pith = rings.iter().map(|r| r.center).collect();
        }
        solid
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
        Ok(Self {
            shape,
            material,
            density,
            grain,
            revision: r.u32()?,
            pith: r.get()?,
        })
    }
}
