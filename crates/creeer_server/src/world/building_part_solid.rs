//! A built part's solid (W3-10): a [`SolidBody`] beside its FEA assembly.
//! Local frame: grain `+Z`, `+X` section `y`, `+Y` section `z`.

use super::building::Built;
use super::*;
use creeer_building::assembly::{Part, Profile};
use creeer_math::glam::DVec3;
use creeer_physics::structure::Section;
use creeer_sim::items::{Form, Piece};
use creeer_sim::save::solids::{SavedPartSolid, SavedProfile};
use creeer_sim::solid::{FaceSurface, STEM_GEN, STEM_SIDES, SolidBase, SolidBody, StemRing};

/// One part of a built structure, as a solid plus the FEA elements it maps
/// to (in the structure's element order at birth; split halves are appended
/// as `insert_node`/`split_member` make them).
#[derive(Clone, Debug)]
pub(super) struct PartSolid {
    pub(super) solid: SolidBody,
    /// Its structure's elements, this part's share of them.
    pub(super) elements: Vec<usize>,
    /// Where along the solid's local axis (m from its birth start) this
    /// (sub-)part's element chain begins: a severed right-hand piece keeps
    /// the coordinates its cells were cut in.
    pub(super) origin_z: f64,
    /// Birth length (m).
    pub(super) length: f64,
    /// Virgin profile its analytic sections come from.
    pub(super) profile: Profile,
}

impl PartSolid {
    /// The solid of `part` (where it lies, of `wood` at `density` kg/m³ and
    /// born heat state `heat` from its row), mapped to `elements`.
    pub(super) fn born(
        part: &Part,
        wood: &str,
        density: f64,
        elements: Vec<usize>,
        heat: creeer_sim::heat_state::SolidHeat,
    ) -> Self {
        let axis = part.end - part.start;
        let length = axis.length().max(1e-6);
        let mut solid = part_solid_of(part.profile, length, wood, density);
        solid.heat = heat;
        Self {
            solid,
            elements,
            origin_z: 0.0,
            length,
            profile: part.profile,
        }
    }

    /// The analytic section at local station `z` (m from the birth start)
    /// of the virgin part: a taper's diameter runs linearly between its
    /// ends, a board's section is its rectangle everywhere.
    pub(super) fn virgin_at(&self, z: f64) -> Section {
        match self.profile {
            Profile::Round { start, end } => {
                let t = (z / self.length).clamp(0.0, 1.0);
                Section::solid_round(start + (end - start) * t)
            }
            Profile::Board { width, depth } => Section::rectangle(width, depth),
        }
    }

    /// This part as a save keeps it.
    pub(super) fn saved(&self) -> SavedPartSolid {
        SavedPartSolid {
            spec: self.solid.spec(),
            elements: self.elements.clone(),
            origin_z: self.origin_z,
            length: self.length,
            profile: match self.profile {
                Profile::Round { start, end } => SavedProfile::Round { start, end },
                Profile::Board { width, depth } => SavedProfile::Board { width, depth },
            },
        }
    }

    /// A part a save kept, as it was saved.
    pub(super) fn from_saved(p: SavedPartSolid) -> Self {
        Self {
            solid: SolidBody::from_spec(p.spec),
            elements: p.elements,
            origin_z: p.origin_z,
            length: p.length,
            profile: match p.profile {
                SavedProfile::Round { start, end } => Profile::Round { start, end },
                SavedProfile::Board { width, depth } => Profile::Board { width, depth },
            },
        }
    }
}

/// A virgin part solid of `profile` and `length` (m) in the local frame
/// above: a board is a box (its length along the grain), a round part a
/// two-ring stem whose rings carry its end radii (area-exact polygons, the
/// stem convention), bark on a round part as it lay.
fn part_solid_of(profile: Profile, length: f64, wood: &str, density: f64) -> SolidBody {
    match profile {
        Profile::Board { width, depth } => {
            let mut solid = SolidBody::from_base(
                SolidBase::Box {
                    half: DVec3::new(0.5 * width, 0.5 * depth, 0.5 * length),
                    surface: FaceSurface::CutWood,
                },
                wood.to_string(),
                density,
                Some(DVec3::Z),
            );
            solid.translate_cells(DVec3::new(0.0, 0.0, 0.5 * length));
            solid
        }
        Profile::Round { start, end } => SolidBody::from_base(
            SolidBase::CurvedStem {
                rings: vec![
                    StemRing {
                        center: DVec3::ZERO,
                        radius: (0.5 * start).max(0.005),
                    },
                    StemRing {
                        center: DVec3::new(0.0, 0.0, length),
                        radius: (0.5 * end).max(0.005),
                    },
                ],
                sides: STEM_SIDES,
                bark: true,
                r#gen: STEM_GEN,
            },
            wood.to_string(),
            density,
            Some(DVec3::Z),
        ),
    }
}

pub(super) fn split_for_piece(parts: &[PartSolid], kept: &[usize]) -> Vec<PartSolid> {
    let mut out = Vec::new();
    for part in parts {
        let elements: Vec<usize> = kept
            .iter()
            .enumerate()
            .filter_map(|(k, e)| part.elements.contains(e).then_some(k))
            .collect();
        if elements.is_empty() {
            continue;
        }
        let mut mine = part.clone();
        mine.elements = elements;
        out.push(mine);
    }
    out
}

/// A piece as a member: half its length along its axis (in its frame), its
/// up, its profile. (Moved from `building_parts.rs` for the line limit.)
pub(super) fn piece_profile(p: &Piece) -> Result<(DVec3, DVec3, Profile), String> {
    match p.form {
        Form::Rod { radius, length } => Ok((
            DVec3::X * (0.5 * length),
            DVec3::Y,
            Profile::Round {
                start: 2.0 * radius,
                end: 2.0 * radius,
            },
        )),
        Form::Block { size } => {
            let mut axes = [(size.x, DVec3::X), (size.y, DVec3::Y), (size.z, DVec3::Z)];
            axes.sort_by(|a, b| b.0.total_cmp(&a.0));
            Ok((
                axes[0].1 * (0.5 * axes[0].0),
                axes[1].1,
                Profile::Board {
                    width: axes[1].0,
                    depth: axes[2].0,
                },
            ))
        }
        _ => Err("only a rod or a block is a part".into()),
    }
}

/// A log's form as an item: a rod of its mean radius.
pub(super) fn log_form(radius: f64, length: f64) -> Form {
    Form::Rod { radius, length }
}

/// Local `(start, end, up, profile, form)` of a loose `SolidBody` wood part:
/// sawn boards (empty `pith`) measure their bounds as a rectangular `Board`,
/// while felled stems/branches follow their `pith` as a round log.
pub(super) fn solid_part_profile(
    solid: &SolidBody,
) -> Result<(DVec3, DVec3, DVec3, Profile, Form), String> {
    if solid.pith.is_empty() {
        let (lo, hi) = solid.bounds().ok_or("it has no shape")?;
        let size = hi - lo;
        let mid = (lo + hi) * 0.5;
        let mut axes = [(size.x, DVec3::X), (size.y, DVec3::Y), (size.z, DVec3::Z)];
        axes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let half = axes[0].1 * (0.5 * axes[0].0);
        let prof = Profile::Board {
            width: axes[1].0,
            depth: axes[2].0,
        };
        Ok((
            mid - half,
            mid + half,
            axes[1].1,
            prof,
            Form::Block { size },
        ))
    } else {
        let first = solid.pith.first().copied().unwrap_or(DVec3::ZERO);
        let last = solid.pith.last().copied().unwrap_or(DVec3::Z);
        let diam = |at: DVec3| {
            solid
                .slice_section(at, DVec3::Z)
                .map_or(0.05, |sec| 2.0 * (sec.area / std::f64::consts::PI).sqrt())
        };
        let (d0, d1) = (diam(first), diam(last));
        let form = log_form(0.25 * (d0 + d1), (last - first).length());
        let prof = Profile::Round { start: d0, end: d1 };
        Ok((first, last, DVec3::X, prof, form))
    }
}

impl ServerWorld {
    /// Body `id`'s part solid born beside its assembly (W3-10 step 1):
    /// one solid per part from its profile, mapped to all its elements.
    /// Called by `make_built` where the structure is single-part.
    pub(super) fn born_part_solid(
        &mut self,
        id: EntityId,
        part: &Part,
        wood: &str,
    ) -> Result<(), String> {
        let row = self.wood(wood)?;
        let (density, heat) = (
            row.density,
            creeer_sim::heat_state::SolidHeat::born(Some(row)),
        );
        let elements: Vec<usize> = {
            let i = self.index(id).ok_or("it is gone")?;
            (0..self.world.bodies[i].structure.element_count()).collect()
        };
        self.building.part_solids.insert(
            id,
            vec![PartSolid::born(part, wood, density, elements, heat)],
        );
        Ok(())
    }

    /// `other`'s part solids taken into `keep`'s (element `offset` added
    /// to theirs, as `Structure::append` renumbered them).
    pub(super) fn absorb_part_solids(&mut self, keep: EntityId, other: EntityId, offset: usize) {
        let Some(mut theirs) = self.building.part_solids.remove(&other) else {
            return;
        };
        for part in &mut theirs {
            for e in &mut part.elements {
                *e += offset;
            }
        }
        self.building
            .part_solids
            .entry(keep)
            .or_default()
            .extend(theirs);
    }

    /// Element `parent` of `id` was split in two (`insert_node`): the
    /// appended second half (the structure's last element now) belongs to
    /// the same part as its parent.
    pub(super) fn note_split_element(&mut self, id: EntityId, parent: usize) {
        let Some(i) = self.index(id) else { return };
        let appended = self.world.bodies[i]
            .structure
            .element_count()
            .saturating_sub(1);
        self.note_element(id, parent, appended);
    }

    /// Appended element `e` of `id` belongs to the part of `parent`.
    pub(super) fn note_element(&mut self, id: EntityId, parent: usize, e: usize) {
        if let Some(parts) = self.building.part_solids.get_mut(&id)
            && let Some(part) = parts.iter_mut().find(|p| p.elements.contains(&parent))
            && !part.elements.contains(&e)
        {
            part.elements.push(e);
        }
    }

    /// A built structure a pre-v24 save kept (no part solids): virgin part
    /// solids rebuilt from its saved elements, run by run of connected
    /// same-wood members, their profiles from their saved sections (the
    /// virgin geometry the save already implies; its partial cuts were
    /// never saved under the old counter either).
    pub(super) fn rebuild_part_solids(&mut self, id: EntityId) {
        if self.building.part_solids.contains_key(&id) {
            return;
        }
        let i = match self.index(id) {
            Some(i) => i,
            None => return,
        };
        let record: Built = match self.building.built.get(&id) {
            Some(r) => r.clone(),
            None => return,
        };
        let s = &self.world.bodies[i].structure;
        let mut runs: Vec<Vec<usize>> = Vec::new();
        for e in 0..s.element_count() {
            let Some((a, _, _)) = s.member(e) else {
                continue;
            };
            let wood = record.woods.get(e).cloned().flatten();
            let joins = runs.last().is_some_and(|run: &Vec<usize>| {
                let last = *run.last().expect("a run");
                record.woods.get(last).cloned().flatten() == wood
                    && s.member(last).is_some_and(|(_, lb, _)| lb == a)
                    && s.member(e).is_some_and(|(ea, _, _)| ea == a)
            });
            if joins {
                runs.last_mut().expect("a run").push(e);
            } else {
                runs.push(vec![e]);
            }
        }
        let mut parts = Vec::new();
        for run in runs {
            let Some(wood) = record.woods.get(run[0]).cloned().flatten() else {
                continue;
            };
            let Ok(density) = self.wood_density(&wood) else {
                continue;
            };
            let (mut length, mut first_ext, mut last_ext, mut round) = (0.0, None, None, true);
            for &e in &run {
                let Some((a, b, _)) = s.member(e) else {
                    continue;
                };
                length += (s.position[b] - s.position[a]).length();
                if let Some(frame) = s.member_frame(e) {
                    if first_ext.is_none() {
                        first_ext = Some(frame.half);
                    }
                    last_ext = Some(frame.half);
                    round = round && frame.round;
                }
            }
            let Some(first) = first_ext else { continue };
            let last = last_ext.unwrap_or(first);
            let profile = if round {
                Profile::Round {
                    start: 2.0 * first[0].min(first[1]),
                    end: 2.0 * last[0].min(last[1]),
                }
            } else {
                Profile::Board {
                    width: 2.0 * 0.5 * (first[0] + last[0]),
                    depth: 2.0 * 0.5 * (first[1] + last[1]),
                }
            };
            let (material, heat) = match self.wood(&wood) {
                Ok(m) => (
                    creeer_physics::structure::Material::from(m.structural(293.15)),
                    creeer_sim::heat_state::SolidHeat::born(Some(m)),
                ),
                Err(_) => continue,
            };
            let mut made = PartSolid::born(
                &Part {
                    start: DVec3::ZERO,
                    end: DVec3::Z * length,
                    up: DVec3::X,
                    profile,
                    material,
                    motion: creeer_building::assembly::Motion {
                        centre: DVec3::ZERO,
                        velocity: DVec3::ZERO,
                        spin: DVec3::ZERO,
                    },
                },
                &wood,
                density,
                run.clone(),
                heat,
            );
            made.length = length;
            parts.push(made);
        }
        if !parts.is_empty() {
            self.building.part_solids.insert(id, parts);
        }
    }
}
