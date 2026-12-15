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

/// Tags a world's fixed geometry with its ground surface values from pack data
/// (none loaded: frictionless fixed geometry).
pub(super) fn tag_ground(world: &mut World, densities: Option<&creeer_sim::items::kit::Densities>) {
    if let Some(d) = densities {
        d.apply_ground(world);
    }
}

impl ServerWorld {
    /// The world a save holds, on `terrain` (its planet's; the save's edits replace its own).
    pub fn from_save(data: Arc<Data>, save: Save, terrain: Arc<Terrain>) -> Self {
        let water = save.water.clone();
        // Fills naming a rock this planet does not have (a poisoned or foreign save) are
        // dropped before they can crash a blow: a save's pits carry no brush indices
        // (below, `Pit::new`), so the rebuilt log leaves nothing dangling.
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
            // A version 1 save: no world was saved with it. `with` tags the
            // ground friction from pack data, as for a new world.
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
        // Laid ids are handed out in order and never reissued, even after the
        // item is picked up: a picked-up laid item leaves `laid` but stays in
        // `taken` (so clients stop drawing it), so the next id must clear
        // both sets. Only ids carrying the laid bit count — the scatter's
        // taken ids share `taken` but are numbered in a different range.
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
        // Legacy felled parts (pre-v24 saves) migrate to born solids after the saved
        // solids are back, below; their records are kept aside here.
        let (legacy_parts, legacy_hinged) = (save.trees.parts.clone(), save.trees.hinged.clone());
        this.restore_trees(save.trees);
        // Each solid's current shape (SOLI, version 18+): the body a solid
        // entity carries in `WRLD` comes back cuttable, cells and all.
        this.solids.bodies = save
            .solids
            .bodies
            .into_iter()
            .map(|(id, spec)| (EntityId(id), creeer_sim::solid::SolidBody::from_spec(spec)))
            .collect();
        this.solids.standing = save
            .solids
            .standing
            .into_iter()
            .map(|(id, spec)| (id, creeer_sim::solid::SolidBody::from_spec(spec)))
            .collect();
        let built_ids: Vec<EntityId> = save.built.iter().map(|(id, _, _)| EntityId(*id)).collect();
        this.migrate_saved_parts(legacy_parts, legacy_hinged);
        // Bonded crowns come back as one compound body each (version 24's
        // separate piece bodies merge here; version 25's are verified).
        this.rebuild_compounds_after_load();
        for (id, items, woods) in save.built {
            (this.building.built).insert(EntityId(id), super::building::Built { items, woods });
        }
        // Each built structure's part solids (SOLI, version 24+): a notched
        // member comes back with its notch. A pre-v24 save kept none:
        // rebuild virgin part solids from its saved elements.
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
        }
        this.next_machine = save.machines.iter().map(|m| m.id + 1).max().unwrap_or(1);
        this.machines = (save.machines.iter())
            .map(|m| super::machines::Placed::restored(m, Powerhouse::new()))
            .collect();
        this
    }

    /// The world as a save.
    pub fn to_save(&self) -> Save {
        let mut parked: Vec<Vec<ParkedBody>> = (self.parked.iter())
            .map(|i| i.bodies.iter().map(parked_body).collect())
            .collect();
        // Bodies on their way back are saved as one more island.
        if !self.returning.is_empty() {
            parked.push(self.returning.iter().map(parked_body).collect());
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
            world: self.world.clone(),
            entities: self
                .ids
                .iter()
                .map(|id| id.0)
                .zip(self.players.iter().cloned())
                .collect(),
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
            trees: self.saved_trees(),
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
                    .map(|(id, s)| (id.0, s.spec()))
                    .collect(),
                standing: (self.solids.standing.iter())
                    .map(|(id, s)| (*id, s.spec()))
                    .collect(),
                parts: (self.building.part_solids.iter())
                    .filter(|(id, _)| self.building.built.contains_key(id))
                    .map(|(id, parts)| (id.0, parts.iter().map(|p| p.saved()).collect()))
                    .collect(),
            },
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
