//! The world as a save (split from persist for the 400-line rule):
//! untouched rooted compounds dematerialise for the save (GS-9).

use super::ServerWorld;
use super::regions::Tag;
use creeer_net::entity::EntityId;
use creeer_sim::save::{ParkedBody, Save, SavedMachine};

impl ServerWorld {
    /// The world as a save. Untouched rooted compounds dematerialise for the
    /// save (GS-9): their bodies, pieces and records are left out entirely —
    /// the tree record regrows the same matter on approach.
    pub fn to_save(&self) -> Save {
        let skip_roots: std::collections::BTreeSet<EntityId> = self
            .trees
            .rooted
            .iter()
            .filter(|(tree, root)| {
                !self.trees.down.contains_key(tree) && self.rooted_untouched(**tree, **root)
            })
            .map(|(_, root)| *root)
            .collect();
        let skip_pieces: std::collections::BTreeSet<EntityId> = skip_roots
            .iter()
            .flat_map(|root| {
                super::solids::compound_pieces(&self.solids, *root)
                    .into_iter()
                    .map(|(pid, _, _)| pid)
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut world = self.world.clone();
        let mut entities: Vec<(u32, Option<String>)> = self
            .ids
            .iter()
            .map(|id| id.0)
            .zip(self.players.iter().cloned())
            .collect();
        if !skip_roots.is_empty() {
            let skip_idx: std::collections::BTreeSet<usize> =
                skip_roots.iter().filter_map(|id| self.index(*id)).collect();
            let map = world.retain_bodies(|i, _| !skip_idx.contains(&i));
            entities = entities
                .into_iter()
                .zip(map)
                .filter(|(_, kept)| kept.is_some())
                .map(|(e, _)| e)
                .collect();
        }
        let kept = |id: u32| !skip_pieces.contains(&EntityId(id));
        let mut parked: Vec<Vec<ParkedBody>> = (self.parked.iter())
            .map(|i| {
                i.bodies
                    .iter()
                    .filter(|(_, t)| kept(t.id.0))
                    .map(parked_body)
                    .collect()
            })
            .filter(|island: &Vec<ParkedBody>| !island.is_empty())
            .collect();
        // Bodies on their way back are saved as one more island.
        if !self.returning.is_empty() {
            let returning: Vec<ParkedBody> = self
                .returning
                .iter()
                .filter(|(_, t)| kept(t.id.0))
                .map(parked_body)
                .collect();
            if !returning.is_empty() {
                parked.push(returning);
            }
        }
        // Each node bond's wind drag area (`BDRA`, additive): kept bonds only, so a
        // reloaded crown re-prices wind with the drag areas it was born with.
        let bond_drags: Vec<(u32, u32, f64)> = self
            .solids
            .bonds
            .iter()
            .filter(|b| {
                !skip_roots.contains(&b.stem)
                    && !skip_pieces.contains(&b.branch)
                    && b.drag_area.is_finite()
            })
            .map(|b| (b.stem.0, b.branch.0, b.drag_area))
            .collect();
        // The sliding-pair gate's partners (`HTID`, additive under save 38): solids the
        // save actually keeps, whose partners it keeps too.
        let slid_partners: Vec<(u32, Vec<u32>)> = self
            .heat_live
            .inward
            .partners_saved()
            .into_iter()
            .filter(|(id, _)| kept(*id))
            .map(|(id, vec)| {
                (
                    id,
                    vec.into_iter().filter(|p| kept(*p)).collect::<Vec<u32>>(),
                )
            })
            .filter(|(_, vec)| !vec.is_empty())
            .collect();
        // Machines catching up are not kept (`Server::save` takes them in first).
        let machines = (self.machines.iter())
            .filter_map(|m| {
                m.house().map(|h| SavedMachine {
                    id: m.id,
                    kind: "powerhouse".into(),
                    at: m.at,
                    born: m.born,
                    snapshot: h.snapshot(),
                })
            })
            .collect();
        Save {
            planet: self.planet.clone(),
            tick: self.tick,
            next_id: self.next_id,
            edits: self.terrain.edits().clone(),
            world,
            entities,
            water: self.surroundings.water(),
            parked,
            machines,
            people: self.saved_people(),
            ages: (self.ages.by_entity.iter())
                .map(|(id, age)| (id.0, *age))
                .collect(),
            items: creeer_sim::save::SavedItems {
                bodies: (self.items.bodies.iter())
                    .map(|(id, item)| (id.0, item.clone()))
                    .collect(),
                pockets: (self.items.pockets.iter())
                    .map(|(id, p)| (id.0, p.clone()))
                    .collect(),
                taken: self.items.taken.clone(),
                laid: (self.items.laid.iter())
                    .map(|(id, (item, at, turn))| (*id, item.clone(), *at, *turn))
                    .collect(),
            },
            trees: self.saved_trees_filtered(&skip_roots, &skip_pieces),
            built: (self.building.built.iter())
                .map(|(id, b)| (id.0, b.items.clone(), b.woods.clone()))
                .collect(),
            // What a spot still owes (its hole is in the edits): dug again, a new brush takes it.
            pits: (self.digging.pits.values())
                .map(|p| (p.centre, p.owed()))
                .filter(|p| p.1 > 0.0)
                .collect(),
            mech: {
                let (parts, belts, next_id, next_belt, revision, elem_state) =
                    self.mech.world.snapshot();
                creeer_sim::save::SavedMech {
                    parts,
                    belts,
                    next_id,
                    next_belt,
                    revision,
                    elem_state,
                }
            },
            solids: creeer_sim::save::SavedSolids {
                bodies: (self.solids.bodies.iter())
                    .filter(|(id, _)| !skip_pieces.contains(id))
                    .map(|(id, s)| (id.0, s.spec()))
                    .collect(),
                // Standing stems save as rooted compound bodies (v38); the
                // legacy standing section is written empty (read for
                // pre-v38 saves in `migrate_legacy_standing`).
                standing: Vec::new(),
                parts: (self.building.part_solids.iter())
                    .filter(|(id, _)| self.building.built.contains_key(id))
                    .map(|(id, parts)| (id.0, parts.iter().map(|p| p.saved()).collect()))
                    .collect(),
            },
            // Live hearths' exact continuation (step 9): parcel history bulks cannot re-derive.
            hearths: {
                let mut all: Vec<creeer_sim::save::SavedHearth> = (self.hot.entries.iter())
                    .map(|e| {
                        let (airflow, exchange, emissivity) = e.site.site_fields();
                        creeer_sim::save::SavedHearth {
                            bed: e.bed.0,
                            airflow_m3_s: airflow,
                            exchange_area_m2: exchange,
                            crucible_emissivity: emissivity,
                            state: e.site.hearth_snapshot(),
                        }
                    })
                    .collect();
                let live_beds: Vec<u32> = all.iter().map(|h| h.bed).collect();
                all.extend(
                    self.hot
                        .pending
                        .iter()
                        .filter(|h| !live_beds.contains(&h.bed))
                        .cloned(),
                );
                all
            },
            slid_partners,
            bond_drags,
            vices: self.saved_vices(),
        }
    }

    /// After load: re-discovers each gear part's solid from persisted matter (live AND
    /// parked) and re-links it; unfound gears draw as their saved numbers say.
    pub(super) fn relink_measured_gears(&mut self) {
        use super::solids::compound_pieces;
        use creeer_math::glam::{DQuat, DVec3};
        use creeer_sim::mech_world::{MeasuredLink, MechKind, bore_phase, measure_gear};
        // Persisted poses by entity: (node pos, turn, shapes rested?).
        let mut poses: std::collections::BTreeMap<EntityId, (DVec3, DQuat, bool)> =
            std::collections::BTreeMap::new();
        for (&entity, solid) in &self.solids.bodies {
            let _ = solid;
            let pose = match self.index(entity) {
                Some(i) => {
                    let s = &self.world.bodies[i].structure;
                    (!s.position.is_empty() && !s.orientation.is_empty()).then(|| {
                        (
                            s.position[0],
                            s.orientation[0],
                            self.world.bodies[i].shapes.is_empty(),
                        )
                    })
                }
                None => self
                    .parked
                    .iter()
                    .flat_map(|island| &island.bodies)
                    .chain(self.returning.iter())
                    .find(|(_, t)| t.id == entity)
                    .and_then(|(body, _)| {
                        let s = &body.structure;
                        (!s.position.is_empty() && !s.orientation.is_empty())
                            .then(|| (s.position[0], s.orientation[0], body.shapes.is_empty()))
                    }),
            };
            if let Some(p) = pose {
                poses.insert(entity, p);
            }
        }
        let solids: Vec<(EntityId, creeer_sim::solid::SolidBody)> = self
            .solids
            .bodies
            .iter()
            .map(|(&id, s)| (id, s.clone()))
            .collect();
        let parts: Vec<creeer_sim::mech_world::MechPart> =
            self.mech.world.parts().cloned().collect();
        for part in &parts {
            let MechKind::Gear { radius, teeth } = part.kind else {
                continue;
            };
            let Some(axle_id) = part.axle else {
                continue;
            };
            if self.mech.world.part(axle_id).is_none() {
                continue;
            }
            for (entity, solid) in &solids {
                if self.mech.world.measured_link_of_entity(entity.0).is_some() {
                    continue;
                }
                let Some(&(pos, turn, shapeless)) = poses.get(entity) else {
                    continue;
                };
                // Mounted-at-save guard + single-piece (existing conventions).
                if !shapeless || compound_pieces(&self.solids, *entity).len() != 1 {
                    continue;
                }
                // Cheap prefilter before any derivation: the centroid rides
                // within eccentricity of the shaft point for a mounted gear.
                let (_, centroid, _) = solid.mass_properties();
                if (pos + turn * centroid - part.world_pos).length() > radius + 0.05
                    || (pos - part.world_pos).length() > radius + 0.5
                {
                    continue;
                }
                let axis_local = (turn.conjugate() * part.world_axis).normalize_or(DVec3::ZERO);
                let Ok(m) = measure_gear(solid, axis_local) else {
                    continue;
                };
                if (m.pitch_radius - radius).abs() > 0.002 || m.teeth != teeth {
                    continue;
                }
                let Ok(band) = self.measured_fit_band(&solid.material, m.bore_radius) else {
                    continue;
                };
                let shaft_radius = match self.mech.world.part(axle_id).map(|p| &p.kind) {
                    Some(MechKind::Axle { radius, .. }) => *radius,
                    _ => continue,
                };
                let clearance = m.bore_radius - shaft_radius;
                if clearance < -band.tight_max_m || clearance > band.loose_max_m {
                    continue;
                }
                let bore_world = pos + turn * m.bore_centre;
                if (bore_world - part.world_pos).length() > 0.02 {
                    continue;
                }
                let phase = bore_phase(axis_local, turn, part.world_axis, part.angle);
                let link = MeasuredLink {
                    entity: entity.0,
                    revision: solid.revision,
                    bore_axis: axis_local,
                    bore_centre: m.bore_centre,
                    phase,
                    inertia: m.inertia_bore,
                };
                if self.mech.world.link_measured_gear(part.id, link) {
                    self.mech.mounted_solids.insert(*entity, part.id);
                    self.pose_measured_body(*entity, part.id);
                    break;
                }
            }
        }
    }
}

fn parked_body((body, tag): &(creeer_physics::world::Body, Tag)) -> ParkedBody {
    ParkedBody {
        id: tag.id.0,
        player: tag.player.clone(),
        body: body.clone(),
        water: tag.water.clone(),
    }
}
