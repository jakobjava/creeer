//! The `SOLI` section (version 18, ADR-0057; v20 external bonds, ADR-0059; v21 pith
//! axes, ADR-0046 addendum): each solid's *current* shape — its
//! `SolidSpec` (recipe if untouched, else tagged cells) — for dynamic solid
//! bodies (by entity id) and for carved standing stems (by tree id). Poses
//! stay in `WRLD`; a solid whose entity is in the world comes back cuttable
//! exactly as saved (the orphan-hull regression).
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

/// A built part's virgin profile (W3-10, save v24): diameters at its two
/// ends for a round part, width (along its up) and depth across it for a
/// board (m). The part solid's own spec carries its current shape; this
/// is the analytic profile its sections were sliced from at birth, so a
/// shrunk section's torsion scaling still has its virgin reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SavedProfile {
    Round { start: f64, end: f64 },
    Board { width: f64, depth: f64 },
}

/// One built part's solid (W3-10): its current shape, which FEA elements
/// of its structure it is, where along its local axis (grain, m from its
/// birth start) its elements' chain begins, its birth length (m), and
/// its virgin profile.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedPartSolid {
    pub spec: crate::solid::codec::SolidSpec,
    pub elements: Vec<usize>,
    pub origin_z: f64,
    pub length: f64,
    pub profile: SavedProfile,
}

/// The solids of a world, as a save keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedSolids {
    /// Dynamic solid bodies, by entity id.
    pub bodies: Vec<(u32, crate::solid::codec::SolidSpec)>,
    /// Carved standing stems, by tree id.
    pub standing: Vec<(u64, crate::solid::codec::SolidSpec)>,
    /// Built structures' part solids (save v24), by structure entity id.
    pub parts: Vec<(u32, Vec<SavedPartSolid>)>,
}

impl SavedSolids {
    /// WRLD and PARK store the envelopes. Restore their derived polygons
    /// from SOLI only for matching loose bodies (compounds have other frames).
    pub(super) fn restore_surfaces(
        &self,
        world: &mut super::World,
        entities: &[(u32, Option<String>)],
        parked: &mut [Vec<super::ParkedBody>],
    ) {
        use crate::solid::MAX_PHYSICS_HULLS;
        use creeer_physics::world::shape::Shape;
        let detailed: std::collections::BTreeMap<_, _> = self
            .bodies
            .iter()
            .filter(|(_, s)| match &s.shape {
                crate::solid::Shape::Cells(c) => c.len() > MAX_PHYSICS_HULLS,
                crate::solid::Shape::Recipe(SolidBase::CurvedStem { rings, .. }) => {
                    rings.len() > MAX_PHYSICS_HULLS + 1
                }
                crate::solid::Shape::Recipe(_) => false,
            })
            .map(|(id, spec)| (*id, spec))
            .collect();
        if detailed.is_empty() {
            return;
        }
        let live = entities.iter().map(|e| e.0).zip(&mut world.bodies);
        let sleeping = parked.iter_mut().flatten().map(|p| (p.id, &mut p.body));
        for (id, body) in live.chain(sleeping) {
            let Some(spec) = detailed.get(&id) else {
                continue;
            };
            let solid = SolidBody::from_spec((*spec).clone());
            let hulls = solid.physics_hulls(solid.mass_properties().1);
            if hulls.len() == body.shapes.len()
                && body.shapes.iter().zip(&hulls).all(|((node, s), h)| {
                    *node == 0 && matches!(s, Shape::Hull(old) if old.vertices() == h.vertices())
                })
            {
                for ((_, shape), hull) in body.shapes.iter_mut().zip(hulls) {
                    *shape = Shape::Hull(std::sync::Arc::new(hull));
                }
            }
        }
    }

    /// Whether there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.standing.is_empty() && self.parts.is_empty()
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
    // Save v24: built part solids, trailing (older sections end above).
    w.varint(s.parts.len() as u64);
    for (id, parts) in &s.parts {
        w.u32(*id);
        w.varint(parts.len() as u64);
        for p in parts {
            w.put(&p.spec);
            w.put(&p.elements);
            w.f64(p.origin_z);
            w.f64(p.length);
            match p.profile {
                SavedProfile::Round { start, end } => {
                    w.u8(0);
                    w.f64(start);
                    w.f64(end);
                }
                SavedProfile::Board { width, depth } => {
                    w.u8(1);
                    w.f64(width);
                    w.f64(depth);
                }
            }
        }
    }
    w.finish()
}

/// The solids from the section's bytes, at save `version` (specs before
/// v20 carry no external bonds; `SolidSpec` decode reads them as empty).
pub(super) fn solids_from(bytes: &[u8], version: u32) -> Result<SavedSolids, SaveError> {
    let mut r = Reader::versioned(bytes, version);
    let bodies = (0..r.count(8)?)
        .map(|_| Ok((r.u32()?, r.get()?)))
        .collect::<Result<_, DecodeError>>()?;
    let standing = (0..r.count(12)?)
        .map(|_| Ok((r.u64()?, r.get()?)))
        .collect::<Result<_, DecodeError>>()?;
    // Save v24 trailing part solids; older saves carry none (their built
    // members rebuild virgin part solids at load, as their partial cuts
    // were never saved either).
    let parts = if r.version() >= 24 {
        (0..r.count(8)?)
            .map(|_| {
                let id = r.u32()?;
                let list = (0..r.count(16)?)
                    .map(|_| {
                        let spec = r.get()?;
                        let elements = r.get()?;
                        let origin_z = r.f64()?;
                        let length = r.f64()?;
                        let profile = match r.u8()? {
                            0 => SavedProfile::Round {
                                start: r.f64()?,
                                end: r.f64()?,
                            },
                            1 => SavedProfile::Board {
                                width: r.f64()?,
                                depth: r.f64()?,
                            },
                            _ => return Err(r.error("unknown part profile")),
                        };
                        Ok(SavedPartSolid {
                            spec,
                            elements,
                            origin_z,
                            length,
                            profile,
                        })
                    })
                    .collect::<Result<_, DecodeError>>()?;
                Ok((id, list))
            })
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    r.end()?;
    Ok(SavedSolids {
        bodies,
        standing,
        parts,
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_opening_survives_live_and_parked_saves() {
        use crate::save::{
            Save,
            tests::{parked_scene, scene},
        };
        use creeer_physics::world::shape::Shape;
        let mut block = SolidBody::from_base(
            SolidBase::Box {
                half: DVec3::splat(0.25),
                surface: FaceSurface::CutWood,
            },
            "spruce_green",
            800.0,
            Some(DVec3::Z),
        );
        assert!(
            block
                .apply(SolidCut::Bore {
                    point: DVec3::new(0.0, 0.0, -0.28),
                    axis: DVec3::Z,
                    radius: 0.03,
                    depth: 0.56,
                    sides: 16,
                    surface: FaceSurface::CutWood
                })
                .changed
        );
        assert!(block.cells().len() > crate::solid::MAX_PHYSICS_HULLS);
        let shapes: Vec<_> = block
            .physics_hulls(block.mass_properties().1)
            .into_iter()
            .map(|h| (0, Shape::Hull(std::sync::Arc::new(h))))
            .collect();
        for (mut save, parked) in [(scene(), false), (parked_scene(), true)] {
            let body = if parked {
                &mut save.parked[0][0].body
            } else {
                &mut save.world.bodies[0]
            };
            body.shapes.clone_from(&shapes);
            save.solids.bodies.push((1, block.spec()));
            let bytes = save.to_bytes();
            let back = Save::from_bytes(&bytes).unwrap();
            let restored = if parked {
                &back.parked[0][0].body
            } else {
                &back.world.bodies[0]
            };
            assert_eq!(restored.shapes, shapes);
            assert_eq!(bytes, back.to_bytes());
        }
    }

    fn one_part() -> SavedSolids {
        let solid = SolidBody::from_base(
            SolidBase::Box {
                half: DVec3::new(0.075, 0.025, 1.0),
                surface: FaceSurface::CutWood,
            },
            "spruce_green",
            800.0,
            Some(DVec3::Z),
        );
        SavedSolids {
            bodies: Vec::new(),
            standing: Vec::new(),
            parts: vec![(
                7,
                vec![SavedPartSolid {
                    spec: solid.spec(),
                    elements: vec![0, 1],
                    origin_z: 0.0,
                    length: 2.0,
                    profile: SavedProfile::Board {
                        width: 0.15,
                        depth: 0.05,
                    },
                }],
            )],
        }
    }

    #[test]
    fn part_solids_round_trip_at_v34() {
        // v26 specs trail their heat state, v32 their marks, v33 their
        // bond fields, v34 their alloy; a v24 section (written before any
        // existed) is the committed v24 fixture's bytes, read in the
        // version tests. Written at today's version, read at today's version.
        let saved = one_part();
        let bytes = solids_bytes(&saved);
        assert_eq!(solids_from(&bytes, crate::save::VERSION), Ok(saved));
    }

    #[test]
    fn a_v23_section_has_no_part_solids() {
        // The pre-v24 layout ends after the standing stems: two counts.
        let mut w = Writer::new();
        w.varint(0);
        w.varint(0);
        let bytes = w.finish();
        let back = solids_from(&bytes, 23).expect("reads");
        assert!(back.parts.is_empty() && back.is_empty());
    }
}
