//! The world to and from a save: its bodies, its entities, its parked islands, its items.

use super::regions::Tag;
use super::{DT, ServerWorld};
use creeer_data::Data;
use creeer_net::entity::EntityId;
use creeer_physics::world::World;
use creeer_sim::lod::Island;
use creeer_sim::planet_gravity;
use creeer_sim::powerhouse::Powerhouse;
use creeer_sim::save::{ParkedBody, Save, SavedMachine};
use creeer_terrain::Terrain;
use creeer_terrain::edits::{Edit, Edits};
use std::sync::Arc;

/// Tags fixed geometry with ground surface values from pack data (none: frictionless).
pub(super) fn tag_ground(world: &mut World, densities: Option<&creeer_sim::items::kit::Densities>) {
    if let Some(d) = densities {
        d.apply_ground(world);
    }
}

impl ServerWorld {
    /// The world a save holds, on `terrain` (its planet's; the save's edits replace its own).
    pub fn from_save(data: Arc<Data>, save: Save, terrain: Arc<Terrain>) -> Self {
        let water = save.water.clone();
        // Fills naming a rock this planet does not have are dropped (a save's
        // pits carry no brush indices, so nothing dangles).
        let rocks = terrain.planet().geology.rocks.rocks.len();
        let mut edits = Edits::default();
        for edit in save.edits.log() {
            let unknown_fill = matches!(edit, Edit::Fill(_, rock) if usize::from(*rock) >= rocks);
            if !unknown_fill {
                edits.push(*edit);
            }
        }
        terrain.set_edits(edits);
        let mut world = save.world;
        if world.planet.is_none() {
            // Version 1 save: no world saved; tag ground as for a new world.
            world = World::new(DT);
            world.planet = Some(planet_gravity(terrain.planet()));
        }
        let mut this = Self::with(data, terrain, world, save.planet, save.tick);
        this.next_id = save.next_id;
        (this.ids, this.players) = save
            .entities
            .into_iter()
            .map(|(id, p)| (EntityId(id), p))
            .unzip();
        this.surroundings.restore(water);
        this.reindex();
        this.restore_people(&save.people);
        this.let_go_after_load();
        this.ages.by_entity = (save.ages.iter())
            .map(|(id, age)| (EntityId(*id), *age))
            .collect();
        for island in save.parked {
            let bodies = (island.into_iter())
                .map(|p| {
                    let tag = Tag {
                        id: EntityId(p.id),
                        player: p.player,
                        water: p.water,
                    };
                    (p.body, tag)
                })
                .collect();
            this.parked.park(Island::new(bodies));
        }
        this.items.bodies = (save.items.bodies.into_iter())
            .map(|(id, item)| (EntityId(id), item))
            .collect();
        this.items.pockets = (save.items.pockets.into_iter())
            .map(|(id, pockets)| (EntityId(id), pockets))
            .collect();
        this.items.taken_set = save.items.taken.iter().copied().collect();
        // Laid ids are handed out in order and never reissued: a picked-up laid item
        // leaves `laid` but stays in `taken`, so the next id clears both (laid bit only).
        this.items.next_laid = (save.items.laid.iter().map(|l| &l.0))
            .chain(save.items.taken.iter())
            .filter(|id| (**id & (1 << 63)) != 0)
            .map(|id| (*id & !(1 << 63)) + 1)
            .max()
            .unwrap_or(0);
        this.items.taken = save.items.taken;
        for (id, item, at, turn) in save.items.laid {
            this.items.laid.insert(id, (item, at, turn));
            this.items.laid_log.push(id);
        }
        // Legacy felled parts (pre-v24) migrate below; records kept aside here.
        let (legacy_parts, legacy_hinged) = (save.trees.parts.clone(), save.trees.hinged.clone());
        this.restore_trees(save.trees);
        // Each solid's current shape (18+): its `WRLD` body comes back cuttable.
        this.solids.bodies = save
            .solids
            .bodies
            .into_iter()
            .map(|(id, spec)| (EntityId(id), creeer_sim::solid::SolidBody::from_spec(spec)))
            .collect();
        // Pre-v38 carved standing stems migrate into rooted compounds (their
        // `TREE` cut summary is consumed there); v38 saves carry roots in
        // `SOLI` bodies like every other solid, restored above.
        this.migrate_legacy_standing(save.solids.standing);
        let built_ids: Vec<EntityId> = save.built.iter().map(|(id, _, _)| EntityId(*id)).collect();
        this.migrate_saved_parts(legacy_parts, legacy_hinged);
        // Bonded crowns come back as one compound body each (24+; 25 verified).
        this.rebuild_compounds_after_load();
        for (id, items, woods) in save.built {
            (this.building.built).insert(EntityId(id), super::building::Built { items, woods });
        }
        // Part solids (24+): a notched member comes back with its notch.
        // Pre-v24 kept none: rebuild virgin from saved elements.
        this.building.part_solids = save
            .solids
            .parts
            .into_iter()
            .map(|(id, parts)| {
                (
                    EntityId(id),
                    parts
                        .into_iter()
                        .map(super::building_part_solid::PartSolid::from_saved)
                        .collect(),
                )
            })
            .collect();
        for id in built_ids {
            this.rebuild_part_solids(id);
        }
        for (at, volume) in save.pits {
            this.digging.pits.insert(
                super::digging::spot(at),
                super::digging::Pit::new(at, volume),
            );
        }
        {
            let (parts, belts, next_id, next_belt, revision, elem_state) = (
                save.mech.parts,
                save.mech.belts,
                save.mech.next_id,
                save.mech.next_belt,
                save.mech.revision,
                save.mech.elem_state,
            );
            this.mech
                .world
                .restore(parts, belts, next_id, next_belt, revision, elem_state);
            // Measured gears re-link from persisted matter (nothing derived stored).
            this.relink_measured_gears();
        }
        // Saved hearths (version 35+): held pending until discovery
        // builds each bed's site (`hot_site_parked.rs`).
        this.hot.pending = save.hearths;
        this.next_machine = save.machines.iter().map(|m| m.id + 1).max().unwrap_or(1);
        this.machines = (save.machines.iter())
            .map(|m| super::machines::Placed::restored(m, Powerhouse::new()))
            .collect();
        this
    }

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
