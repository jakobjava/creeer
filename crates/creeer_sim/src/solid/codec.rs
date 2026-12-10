//! Binary codec for `SolidBase`/`SolidCut`/`Shape`/`FaceSurface` (ADR-0057).

use super::{
    ConvexCell, ConvexFace, FaceSurface, PlaneExtent, Shape, SolidBase, SolidBody, SolidCut,
    StemRing,
};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};

impl Encode for FaceSurface {
    fn encode(&self, w: &mut Writer) {
        w.u8(match self {
            Self::Bark => 0,
            Self::CutWood => 1,
            Self::Natural => 2,
            Self::Split => 3,
            Self::Flaked => 4,
        });
    }
}

impl Decode for FaceSurface {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(Self::Bark),
            1 => Ok(Self::CutWood),
            2 => Ok(Self::Natural),
            3 => Ok(Self::Split),
            4 => Ok(Self::Flaked),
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
            Self::CurvedStem {
                rings,
                sides,
                bark,
                r#gen,
            } => {
                w.u8(1);
                w.varint(rings.len() as u64);
                for ring in rings {
                    w.put(&ring.center);
                    w.f64(ring.radius);
                }
                w.u8(*sides);
                w.u8(u8::from(*bark));
                w.u32(*r#gen);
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
                Ok(Self::CurvedStem {
                    rings,
                    sides,
                    bark,
                    r#gen: r.u32()?,
                })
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
                        // Flag 2: the oriented rectangle (ADR-0052). Flag 1 was the
                        // pre-0052 scalar square (centre + radius); the decoder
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
            } // Tags 4/5 were `KeepComponent`/`Translate`, deleted with the
              // replay log (ADR-0057); no writer emits them again.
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
                    // Legacy (pre-0052, save/protocol v16-era): scalar square patch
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
            4 | 5 => Err(r.error("deleted cut kind (KeepComponent/Translate)")),
            _ => Err(r.error("unknown solid cut")),
        }
    }
}

impl Encode for ConvexCell {
    fn encode(&self, w: &mut Writer) {
        w.varint(self.vertices.len() as u64);
        for v in &self.vertices {
            w.put(v);
        }
        w.varint(self.faces.len() as u64);
        for f in &self.faces {
            w.put(&f.normal);
            w.f64(f.offset);
            w.put(&f.ring);
            w.put(&f.surface);
        }
    }
}

impl Decode for ConvexCell {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let vertices = (0..r.count(24)?)
            .map(|_| r.get())
            .collect::<Result<Vec<_>, DecodeError>>()?;
        let faces = (0..r.count(16)?)
            .map(|_| {
                Ok(ConvexFace {
                    normal: r.get()?,
                    offset: r.finite()?,
                    ring: r.get()?,
                    surface: r.get()?,
                })
            })
            .collect::<Result<Vec<_>, DecodeError>>()?;
        // Volume, centroid and bounds are derived: rebuilt exactly as the
        // clip built them, so stored cells round-trip bit-identically.
        ConvexCell::from_mesh(vertices, faces).ok_or_else(|| r.error("degenerate cell"))
    }
}

impl Encode for Shape {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Recipe(base) => {
                w.u8(0);
                w.put(base);
            }
            Self::Cells(cells) => {
                w.u8(1);
                w.varint(cells.len() as u64);
                for c in cells.iter() {
                    w.put(c);
                }
            }
        }
    }
}

impl Decode for Shape {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(Self::Recipe(r.get()?)),
            1 => {
                let cells = (0..r.count(64)?)
                    .map(|_| r.get())
                    .collect::<Result<Vec<_>, DecodeError>>()?;
                Ok(Self::Cells(cells.into()))
            }
            _ => Err(r.error("unknown shape")),
        }
    }
}

/// Network/save payload for a [`SolidBody`]: its *current* shape (recipe
/// if untouched, else tagged cells), material, density, grain, revision.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidSpec {
    pub shape: Shape,
    pub material: String,
    pub density: f64,
    pub grain: Option<creeer_math::glam::DVec3>,
    pub revision: u32,
    /// The stem's pith axis (body-local points, index-aligned with a recipe's rings;
    /// empty for non-stems and for shapes decoded from pre-pith saves, whose axis
    /// `from_spec` derives from the recipe rings when there is one).
    pub pith: Vec<creeer_math::glam::DVec3>,
}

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
