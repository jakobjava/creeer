//! The `SOLI` section (version 18, ADR-0057; v19 adds each stem solid's
//! stored pith axis, ADR-0046 addendum one-tree-look): each solid's
//! *current* shape — its `SolidSpec` (recipe if untouched, else tagged
//! cells) — for dynamic solid bodies (by entity id) and for carved standing
//! stems (by tree id). Poses stay in `WRLD`; a solid whose entity is in the
//! world comes back cuttable exactly as saved (the orphan-hull regression).
//!
//! Pre-v18 saves stored no solid shapes, so there is nothing to migrate
//! here: their orphan `WRLD` bodies stay as saved (geometry is never
//! fabricated). The one live legacy replay is `standing_stem_solid` below,
//! rebuilding a carved stem from the `TREE` cut summary.

use super::SaveError;
use crate::solid::{FaceSurface, STEM_GEN, STEM_SIDES, SolidBase, SolidBody, SolidCut, StemRing};
use crate::trees::{Cut, Tree};
use creeer_math::codec::{DecodeError, Reader, Writer};
use creeer_math::det;
use creeer_math::glam::DVec3;

/// The solids of a world, as a save keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedSolids {
    /// Dynamic solid bodies, by entity id.
    pub bodies: Vec<(u32, crate::solid::codec::SolidSpec)>,
    /// Carved standing stems, by tree id.
    pub standing: Vec<(u64, crate::solid::codec::SolidSpec)>,
}

impl SavedSolids {
    /// Whether there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.standing.is_empty()
    }
}

/// The solids as the section holds them.
pub(super) fn solids_bytes(s: &SavedSolids) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(s.bodies.len() as u64);
    for (id, spec) in &s.bodies {
        w.u32(*id);
        w.put(spec);
    }
    w.varint(s.standing.len() as u64);
    for (id, spec) in &s.standing {
        w.u64(*id);
        w.put(spec);
    }
    w.finish()
}

/// One saved spec: current layout from v20 (pith axis included); a v18/v19 spec
/// ends at its revision and decodes with an empty axis (`from_spec` derives a
/// recipe stem's axis from its rings).
fn spec_from(
    r: &mut Reader<'_>,
    version: u32,
) -> Result<crate::solid::codec::SolidSpec, DecodeError> {
    if version >= 19 {
        return r.get();
    }
    let shape: crate::solid::Shape = r.get()?;
    let bytes = r.bytes_with_length()?;
    let material = String::from_utf8(bytes.to_vec()).map_err(|_| r.error("bad utf8"))?;
    let density = r.finite()?;
    let grain = match r.u8()? {
        0 => None,
        1 => Some(r.get()?),
        _ => return Err(r.error("bad grain flag")),
    };
    Ok(crate::solid::codec::SolidSpec {
        shape,
        material,
        density,
        grain,
        revision: r.u32()?,
        pith: Vec::new(),
    })
}

/// The solids from the section's bytes (`version` is the save's, for the
/// spec layout: v20 carries pith axes, v18/v19 do not).
pub(super) fn solids_from(bytes: &[u8], version: u32) -> Result<SavedSolids, SaveError> {
    let mut r = Reader::new(bytes);
    let bodies = (0..r.count(8)?)
        .map(|_| Ok((r.u32()?, spec_from(&mut r, version)?)))
        .collect::<Result<_, DecodeError>>()?;
    let standing = (0..r.count(12)?)
        .map(|_| Ok((r.u64()?, spec_from(&mut r, version)?)))
        .collect::<Result<_, DecodeError>>()?;
    r.end()?;
    Ok(SavedSolids { bodies, standing })
}

/// Builds the lower curved-stem [`SolidBody`] for a standing tree, replaying
/// any pre-existing notches from `existing` (e.g. `notch_tree` or save
/// restore) so the 3D geometry matches. Moved here from the server's
/// `spawn.rs` so the one replay of the legacy summary lives with migration;
/// runtime callers delegate to this single implementation.
pub fn standing_stem_solid(
    grown: &Tree,
    wood: &str,
    cut_z: f64,
    existing: Option<&Cut>,
) -> SolidBody {
    let cut_top = (cut_z + 1.3).min(grown.height).max(2.2).min(grown.height);
    let segs = 5usize;
    let rings = (0..=segs)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let h = cut_top * (k as f64 / segs as f64);
            StemRing {
                center: DVec3::new(0.0, 0.0, h),
                radius: grown.radius(h).max(0.02),
            }
        })
        .collect();
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings,
            sides: STEM_SIDES,
            bark: true,
            r#gen: STEM_GEN,
        },
        wood.to_string(),
        grown.density,
        Some(DVec3::Z),
    );
    if let Some(cut) = existing {
        let r = grown.radius(cut.z);
        for notch in cut.notches(r) {
            if notch.depth <= 1e-4 {
                continue;
            }
            let from = DVec3::new(det::cos(notch.azimuth), det::sin(notch.azimuth), 0.0);
            let point = DVec3::new(0.0, 0.0, cut.z) + from * r;
            let edge = DVec3::Z.cross(from).normalize_or(DVec3::Y);
            // Half the 45° notch opening the legacy summary was played
            // with (pinned here: migration replays history as it was).
            let half_angle = (0.5 * std::f64::consts::FRAC_PI_4).clamp(0.15, 0.6);
            solid.apply(SolidCut::Wedge {
                point,
                into: -from,
                edge,
                depth: notch.depth,
                half_angle,
                half_width: (r * 1.5).max(0.20),
                surface: FaceSurface::CutWood,
            });
        }
    }
    solid
}
