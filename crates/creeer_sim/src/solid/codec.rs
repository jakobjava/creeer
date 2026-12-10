//! Deterministic binary codec (`creeer_math::codec`) for [`SolidBase`], [`SolidCut`], and
//! [`FaceSurface`], enabling compact network replication and save/load of edited solids.

use super::{FaceSurface, PlaneExtent, SolidBase, SolidBody, SolidCut, StemRing};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

impl Encode for FaceSurface {
    fn encode(&self, w: &mut Writer) {
        w.u8(match self {
            Self::Bark => 0,
            Self::CutWood => 1,
            Self::Natural => 2,
        });
    }
}

impl Decode for FaceSurface {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(Self::Bark),
            1 => Ok(Self::CutWood),
            2 => Ok(Self::Natural),
            _ => Err(r.error("unknown face surface")),
        }
    }
}

impl Encode for SolidBase {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Box { half, surface } => {
                w.u8(0);
                w.put(half);
                w.put(surface);
            }
            Self::CurvedStem { rings, sides, bark } => {
                w.u8(1);
                w.varint(rings.len() as u64);
                for ring in rings {
                    w.put(&ring.center);
                    w.f64(ring.radius);
                }
                w.u8(*sides);
                w.u8(u8::from(*bark));
            }
            Self::Lump { half, surface } => {
                w.u8(2);
                w.put(half);
                w.put(surface);
            }
        }
    }
}

impl Decode for SolidBase {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(Self::Box {
                half: r.get()?,
                surface: r.get()?,
            }),
            1 => {
                let rings = (0..r.count(32)?)
                    .map(|_| {
                        Ok(StemRing {
                            center: r.get()?,
                            radius: r.finite()?,
                        })
                    })
                    .collect::<Result<Vec<_>, DecodeError>>()?;
                let sides = r.u8()?;
                let bark = r.u8()? != 0;
                Ok(Self::CurvedStem { rings, sides, bark })
            }
            2 => Ok(Self::Lump {
                half: r.get()?,
                surface: r.get()?,
            }),
            _ => Err(r.error("unknown solid base")),
        }
    }
}

impl Encode for SolidCut {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Wedge {
                point,
                into,
                edge,
                depth,
                half_angle,
                half_width,
                surface,
            } => {
                w.u8(0);
                w.put(point);
                w.put(into);
                w.put(edge);
                w.f64(*depth);
                w.f64(*half_angle);
                w.f64(*half_width);
                w.put(surface);
            }
            Self::Plane {
                point,
                normal,
                kerf,
                extent,
                surface,
            } => {
                w.u8(1);
                w.put(point);
                w.put(normal);
                w.f64(*kerf);
                match extent {
                    Some(e) => {
                        // Flag 2: the oriented rectangle (ADR-00XX). Flag 1 was the
                        // pre-00XX scalar square (centre + radius); the decoder
                        // below still reads it (migration), the encoder never
                        // writes it again.
                        w.u8(2);
                        w.put(&e.center);
                        w.put(&e.along);
                        w.f64(e.half_along);
                        w.put(&e.across);
                        w.f64(e.half_across);
                    }
                    None => w.u8(0),
                }
                w.put(surface);
            }
            Self::Peel {
                point,
                radius,
                depth,
            } => {
                w.u8(2);
                w.put(point);
                w.f64(*radius);
                w.f64(*depth);
            }
            Self::Bore {
                point,
                axis,
                radius,
                depth,
                sides,
                surface,
            } => {
                w.u8(3);
                w.put(point);
                w.put(axis);
                w.f64(*radius);
                w.f64(*depth);
                w.u8(*sides);
                w.put(surface);
            }
            Self::KeepComponent { point } => {
                w.u8(4);
                w.put(point);
            }
            Self::Translate { delta } => {
                w.u8(5);
                w.put(delta);
            }
        }
    }
}

impl Decode for SolidCut {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(Self::Wedge {
                point: r.get()?,
                into: r.get()?,
                edge: r.get()?,
                depth: r.finite()?,
                half_angle: r.finite()?,
                half_width: r.finite()?,
                surface: r.get()?,
            }),
            1 => {
                let point = r.get()?;
                let normal: creeer_math::glam::DVec3 = r.get()?;
                let kerf = r.finite()?;
                let extent = match r.u8()? {
                    0 => None,
                    // Legacy (pre-00XX, save/protocol v16-era): scalar square patch
                    // (centre, radius). It rebuilds as the oriented rectangle the
                    // old clip used: `along` is the normal's orthonormal vector
                    // (the old `plane_slab` square axes), both halves the radius,
                    // so migrated bytes cut exactly what they cut before.
                    1 => {
                        let center = r.get()?;
                        let radius: f64 = r.finite()?;
                        let n = normal.normalize_or_zero();
                        let along = if n == creeer_math::glam::DVec3::ZERO {
                            creeer_math::glam::DVec3::X
                        } else {
                            n.any_orthonormal_vector()
                        };
                        Some(PlaneExtent {
                            center,
                            along,
                            half_along: radius,
                            across: n.cross(along),
                            half_across: radius,
                        })
                    }
                    2 => Some(PlaneExtent {
                        center: r.get()?,
                        along: r.get()?,
                        half_along: r.finite()?,
                        across: r.get()?,
                        half_across: r.finite()?,
                    }),
                    _ => return Err(r.error("bad extent flag")),
                };
                let surface = r.get()?;
                Ok(Self::Plane {
                    point,
                    normal,
                    kerf,
                    extent,
                    surface,
                })
            }
            2 => Ok(Self::Peel {
                point: r.get()?,
                radius: r.finite()?,
                depth: r.finite()?,
            }),
            3 => Ok(Self::Bore {
                point: r.get()?,
                axis: r.get()?,
                radius: r.finite()?,
                depth: r.finite()?,
                sides: r.u8()?,
                surface: r.get()?,
            }),
            4 => Ok(Self::KeepComponent { point: r.get()? }),
            5 => Ok(Self::Translate { delta: r.get()? }),
            _ => Err(r.error("unknown solid cut")),
        }
    }
}

/// Compact network/save payload for a [`SolidBody`]: replays deterministically to exact cells.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidSpec {
    pub base: SolidBase,
    pub cuts: Vec<SolidCut>,
    pub material: String,
    pub density: f64,
    pub grain: Option<creeer_math::glam::DVec3>,
    /// The stem's pith axis (body-local points; empty for non-stems). Trailing field:
    /// pre-pith payloads decode to empty and `from_spec` derives the axis from the base
    /// rings and the replayed translates instead.
    pub pith: Vec<creeer_math::glam::DVec3>,
}

impl SolidBody {
    /// Extracts the compact replayable specification of this solid.
    pub fn spec(&self) -> SolidSpec {
        SolidSpec {
            base: self.base.clone(),
            cuts: self.cuts.clone(),
            material: self.material.clone(),
            density: self.density,
            grain: self.grain,
            pith: self.pith.clone(),
        }
    }

    /// Reconstructs a solid from its compact specification.
    pub fn from_spec(spec: SolidSpec) -> Self {
        let pith = spec.pith.clone();
        let mut solid = Self::replay(
            spec.base,
            spec.cuts,
            spec.material,
            spec.density,
            spec.grain,
        );
        // A stored axis wins (it carries the grown eccentricity replay cannot rebuild);
        // a pre-pith payload keeps the replay-derived ring centres.
        if !pith.is_empty() {
            solid.pith = pith;
        }
        solid
    }
}

impl Encode for SolidSpec {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.base);
        w.put(&self.cuts);
        w.bytes_with_length(self.material.as_bytes());
        w.f64(self.density);
        match self.grain {
            Some(g) => {
                w.u8(1);
                w.put(&g);
            }
            None => w.u8(0),
        }
        w.put(&self.pith);
    }
}

impl Decode for SolidSpec {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let base = r.get()?;
        let cuts = r.get()?;
        let bytes = r.bytes_with_length()?;
        let material = String::from_utf8(bytes.to_vec()).map_err(|_| r.error("bad utf8"))?;
        let density = r.finite()?;
        let grain = match r.u8()? {
            0 => None,
            1 => Some(r.get()?),
            _ => return Err(r.error("bad grain flag")),
        };
        // Trailing pith axis: absent (0 bytes left) in pre-pith payloads.
        let pith = if r.remaining() > 0 {
            r.get()?
        } else {
            Vec::new()
        };
        Ok(Self {
            base,
            cuts,
            material,
            density,
            grain,
            pith,
        })
    }
}
