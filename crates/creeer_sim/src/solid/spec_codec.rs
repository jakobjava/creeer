//! Binary codec for `Bond`/`BondEnd` and `SolidSpec` (split from
//! `codec.rs` for the 400-line limit). `SolidSpec` carries stored external
//! bonds trailing since save v20, the stem pith axis since v21, the heat
//! state since v26, face marks since v32 and alloy composition with its
//! recorded cooling rate since v33; readers below those
//! (`Reader::versioned` from the SOLI section) decode the missing fields
//! empty/cold — the one migration site. A `Bond` trails its anchor points,
//! carried mass and drag area since save v33 (protocol 56); readers below
//! 33 decode anchors at the centroid and zeros, as internal derivation
//! does. Standalone spec bytes (network, protocol 44+) always carry all
//! of them.

use super::bonds::{BodyId, Bond, BondEnd, NodeId};
use super::{Shape, SolidBase, SolidBody};
use crate::heat_state::SolidHeat;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// Network/save payload for a [`SolidBody`]: its *current* shape (recipe
/// if untouched, else tagged cells), material, density, grain, revision,
/// stored external bonds, pith axis and heat state.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidSpec {
    pub shape: Shape,
    pub material: String,
    pub density: f64,
    pub grain: Option<DVec3>,
    pub revision: u32,
    /// The stem's pith axis (body-local points, index-aligned with a recipe's rings;
    /// empty for non-stems and for shapes decoded from pre-pith saves, whose axis
    /// `from_spec` derives from the recipe rings when there is one).
    pub pith: Vec<DVec3>,
    pub external: Vec<Bond>,
    /// Temperature, moisture and char state (save v25+; older payloads decode cold).
    pub heat: SolidHeat,
    /// Marks laid on its faces (save v32+; older payloads decode empty —
    /// no pre-marks solid ever carried one).
    pub marks: Vec<super::marks::Mark>,
    /// Shavings taken off its faces (save v40+; older payloads decode empty).
    pub shaved: Vec<super::Shaved>,
    /// Alloy constituent fractions (pool names by mass share) for a solid
    /// born from a frozen pool (save v33+; older payloads decode empty —
    /// no pre-casting solid was ever an alloy casting).
    pub alloy: Vec<(String, f64)>,
    /// Cooling rate (K/s) recorded at its freezing (save v33+; older
    /// payloads decode 0, unrecorded).
    pub cooling_rate_k_s: f64,
    /// Uncut material's origin in current body-local coordinates (m; save v39+).
    pub grain_origin: DVec3,
    /// Parent timber's deterministic appearance seed (`0`: derive from entity id; save v39+).
    pub paint_seed: u32,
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
            external: self.external.clone(),
            pith: self.pith.clone(),
            heat: self.heat,
            marks: self.marks.clone(),
            shaved: self.shaved.clone(),
            alloy: self.alloy.clone(),
            cooling_rate_k_s: self.cooling_rate_k_s,
            grain_origin: self.grain_origin,
            paint_seed: self.paint_seed,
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
            external: spec.external,
            heat: spec.heat,
            marks: spec.marks,
            shaved: spec.shaved,
            alloy: spec.alloy,
            cooling_rate_k_s: spec.cooling_rate_k_s,
            grain_origin: spec.grain_origin,
            paint_seed: spec.paint_seed,
            severed: std::collections::BTreeSet::new(),
            cache: std::cell::RefCell::new(None),
            hull_cache: std::cell::RefCell::new(None),
            measured: std::cell::RefCell::new(None),
            pith: spec.pith,
        };
        // A pre-pith payload (a v18/v20 save) carries no axis: derive a recipe stem's
        // from its rings (the grown eccentricity is lost on those saves only).
        if solid.pith.is_empty()
            && let Shape::Recipe(SolidBase::CurvedStem { rings, .. }) = &solid.shape
        {
            solid.pith = rings.iter().map(|r| r.center).collect();
        }
        solid
    }
}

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
        w.put(&self.a_at);
        w.put(&self.b_at);
        w.f64(self.carried_kg);
        w.f64(self.drag_area);
    }
}

impl Decode for Bond {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let a = r.get()?;
        let b = r.get()?;
        let area = r.finite()?;
        let normal = r.get()?;
        let centroid = r.get()?;
        let t_peak = r.finite()?;
        let g_c = r.finite()?;
        let damage = r.finite()?;
        let slip = r.get::<DVec3>()?;
        // Save v33+ (standalone network bytes always): trailing anchor
        // points, carried mass and drag area. Older SOLI bytes stored
        // none — anchors read at the centroid, masses at zero, exactly
        // the internal-derivation defaults.
        let (a_at, b_at, carried_kg, drag_area) = if r.version() >= 33 {
            (r.get()?, r.get()?, r.finite()?, r.finite()?)
        } else {
            (centroid, centroid, 0.0, 0.0)
        };
        Ok(Self {
            a,
            b,
            area,
            normal,
            centroid,
            t_peak,
            g_c,
            damage,
            slip,
            a_at,
            b_at,
            carried_kg,
            drag_area,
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
        w.put(&self.heat);
        w.put(&self.marks);
        w.varint(self.alloy.len() as u64);
        for (name, share) in &self.alloy {
            w.put(name);
            w.f64(*share);
        }
        w.f64(self.cooling_rate_k_s);
        w.put(&self.grain_origin);
        w.u32(self.paint_seed);
        w.put(&self.shaved);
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
        // Save v26+: trailing heat state. Older SOLI bytes stored none and
        // their solids were never hot (no player-loop heat source existed).
        let heat = if r.version() >= 26 {
            r.get()?
        } else {
            SolidHeat::cold()
        };
        // Save v32+: trailing face marks. Older SOLI bytes stored none
        // (marks did not exist) and decode empty, never fabricated.
        // Each mark is 49 bytes (two DVec3 + style), so the count is
        // bounded by the bytes left at that size, and by the lay cap.
        let marks = if r.version() >= 32 {
            let marks: Vec<super::marks::Mark> = (0..r.count(49)?)
                .map(|_| r.get())
                .collect::<Result<Vec<_>, DecodeError>>()?;
            if marks.len() > super::marks::MAX_MARKS {
                return Err(r.error("more marks than a solid may carry"));
            }
            marks
        } else {
            Vec::new()
        };
        // Save v33+: trailing alloy composition and recorded cooling rate.
        // Older SOLI bytes stored neither (no solid was ever born from a
        // pool) and decode empty/zero — the one migration site. Each entry
        // is at least 9 bytes (a name length varint + an f64 share).
        let (alloy, cooling_rate_k_s) = if r.version() >= 34 {
            let entries = (0..r.count(9)?)
                .map(|_| {
                    let name: String = r.get()?;
                    let share = r.finite()?;
                    if !(0.0..=1.0).contains(&share) {
                        return Err(r.error("alloy share outside [0, 1]"));
                    }
                    Ok((name, share))
                })
                .collect::<Result<Vec<_>, DecodeError>>()?;
            let cooling = r.finite()?;
            if cooling < 0.0 {
                return Err(r.error("cooling rate negative"));
            }
            (entries, cooling)
        } else {
            (Vec::new(), 0.0)
        };
        let (grain_origin, paint_seed) = if r.version() >= 39 {
            (r.get()?, r.u32()?)
        } else {
            (DVec3::ZERO, 0)
        };
        // Save v40+: trailing shavings, 80 bytes each.
        let shaved = if r.version() >= 40 {
            let shaved = (0..r.count(80)?)
                .map(|_| r.get())
                .collect::<Result<Vec<super::Shaved>, DecodeError>>()?;
            if shaved.len() > super::MAX_SHAVED {
                return Err(r.error("more shavings than a solid may carry"));
            }
            shaved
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
            heat,
            marks,
            shaved,
            alloy,
            cooling_rate_k_s,
            grain_origin,
            paint_seed,
        })
    }
}
