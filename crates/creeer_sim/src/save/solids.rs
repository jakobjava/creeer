//! The `SOLI` section (version 18, ADR-00XX shape-truth): each solid's
//! *current* shape — its `SolidSpec` (recipe if untouched, else tagged
//! cells) — for dynamic solid bodies (by entity id) and for carved standing
//! stems (by tree id). Poses stay in `WRLD`; a solid whose entity is in the
//! world comes back cuttable exactly as saved (the orphan-hull regression).
//!
//! Migration also lives here, in one place: pre-v18 `SolidSpec` bytes (base
//! plus a cut log, tags 4/5 = the deleted `KeepComponent`/`Translate`) decode
//! and replay **once** into current cells. No runtime path replays a log.

use super::SaveError;
use crate::solid::{FaceSurface, PlaneExtent, STEM_GEN, SolidBase, SolidBody, SolidCut, StemRing};
use crate::trees::{Cut, Tree};
use creeer_math::codec::{DecodeError, Reader, Writer};
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Polygon sides of a standing-stem solid: matches the server's `STEM_SIDES`
/// (`world/solids.rs`); one value so a migrated stem and a promoted log of
/// the same tree agree to the last face.
const STEM_SIDES: u8 = 20;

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

/// The solids from the section's bytes.
pub(super) fn solids_from(bytes: &[u8]) -> Result<SavedSolids, SaveError> {
    let mut r = Reader::new(bytes);
    let bodies = (0..r.count(8)?)
        .map(|_| Ok((r.u32()?, r.get()?)))
        .collect::<Result<_, DecodeError>>()?;
    let standing = (0..r.count(12)?)
        .map(|_| Ok((r.u64()?, r.get()?)))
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

/// Migrates one pre-v18 `SolidSpec` (base + cut log) by replaying its log
/// once into current cells. The only place a log is ever replayed.
pub fn migrate_legacy_spec(bytes: &[u8]) -> Result<SolidBody, SaveError> {
    let mut r = Reader::new(bytes);
    let base = legacy_base(&mut r)?;
    let mut solid = SolidBody::from_base(base, "", 0.0, None);
    for _ in 0..r.count(8)? {
        legacy_cut(&mut r, &mut solid)?;
    }
    let material =
        String::from_utf8(r.bytes_with_length()?.to_vec()).map_err(|_| r.error("bad utf8"))?;
    solid.material = material;
    solid.density = r.finite()?;
    solid.grain = match r.u8()? {
        0 => None,
        1 => Some(r.get()?),
        _ => return Err(r.error("bad grain flag").into()),
    };
    r.end()?;
    Ok(solid)
}

fn legacy_base(r: &mut Reader<'_>) -> Result<SolidBase, DecodeError> {
    match r.u8()? {
        0 => Ok(SolidBase::Box {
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
            Ok(SolidBase::CurvedStem {
                rings,
                sides,
                bark,
                r#gen: STEM_GEN,
            })
        }
        2 => Ok(SolidBase::Lump {
            half: r.get()?,
            surface: r.get()?,
        }),
        _ => Err(r.error("unknown legacy solid base")),
    }
}

fn legacy_cut(r: &mut Reader<'_>, solid: &mut SolidBody) -> Result<(), DecodeError> {
    match r.u8()? {
        0 => {
            solid.apply(SolidCut::Wedge {
                point: r.get()?,
                into: r.get()?,
                edge: r.get()?,
                depth: r.finite()?,
                half_angle: r.finite()?,
                half_width: r.finite()?,
                surface: r.get()?,
            });
        }
        1 => {
            let point = r.get()?;
            let normal: DVec3 = r.get()?;
            let kerf = r.finite()?;
            let extent = match r.u8()? {
                0 => None,
                1 => {
                    let center = r.get()?;
                    let radius: f64 = r.finite()?;
                    let n = normal.normalize_or_zero();
                    let along = if n == DVec3::ZERO {
                        DVec3::X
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
            solid.apply(SolidCut::Plane {
                point,
                normal,
                kerf,
                extent,
                surface: r.get()?,
            });
        }
        2 => {
            solid.apply(SolidCut::Peel {
                point: r.get()?,
                radius: r.finite()?,
                depth: r.finite()?,
            });
        }
        3 => {
            solid.apply(SolidCut::Bore {
                point: r.get()?,
                axis: r.get()?,
                radius: r.finite()?,
                depth: r.finite()?,
                sides: r.u8()?,
                surface: r.get()?,
            });
        }
        4 => {
            let point: DVec3 = r.get()?;
            let frags = solid.connected_components();
            if let Some(best) = frags.into_iter().min_by(|a, b| {
                let near = |s: &SolidBody| {
                    s.cells()
                        .iter()
                        .map(|c| c.centroid.distance_squared(point))
                        .fold(f64::INFINITY, f64::min)
                };
                near(a).total_cmp(&near(b))
            }) {
                *solid = best;
            }
        }
        5 => {
            let delta: DVec3 = r.get()?;
            solid.translate_cells(delta);
        }
        _ => return Err(r.error("unknown legacy solid cut")),
    }
    Ok(())
}
