//! The world to and from a save: its bodies, its entities, its parked islands, its items.

use super::regions::Tag;
use super::{DT, ServerWorld};
use creeer_data::Data;
use creeer_net::entity::EntityId;
use creeer_physics::world::World;
use creeer_sim::lod::Island;
use creeer_sim::planet_gravity;
use creeer_sim::powerhouse::Powerhouse;
use creeer_sim::save::Save;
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
        // Bond drag areas ride their own optional section (`BDRA`): older saves carry
        // none and reload cold-gated, their bonds pricing wind at zero drag.
        for (stem, branch, area) in &save.bond_drags {
            if let Some(b) = this
                .solids
                .bonds
                .iter_mut()
                .find(|b| b.stem.0 == *stem && b.branch.0 == *branch)
            {
                b.drag_area = *area;
            }
        }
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
        // Let-pass pairs are not saved (physics save.rs): re-let hinged
        // severed pairs pass (GS-9 go_over), whose faces may still rest
        // interpenetrated on their conjugate stump faces.
        {
            let hinged: Vec<EntityId> = this.trees.hinged.iter().copied().collect();
            for stem in hinged {
                if let (Some(tree), Some(si)) =
                    (this.solids.stems.get(&stem).copied(), this.index(stem))
                    && let Some(stump) = this.rooted_of(tree)
                    && let Some(ri) = this.index(stump)
                {
                    this.world.let_pass(si, ri);
                    this.trees.severed_pairs.insert((stem, stump), this.tick);
                }
            }
        }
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
        // Restore each saved part's true integrated element masses without
        // altering the already-saved node mass/inertia arrays (zero save
        // format churn).
        let loaded_part_ids: Vec<EntityId> = this.building.part_solids.keys().copied().collect();
        for id in loaded_part_ids {
            let Some(i) = this.index(id) else {
                continue;
            };
            let parts = &this.building.part_solids[&id];
            let s = &mut this.world.bodies[i].structure;
            for part in parts {
                let chain = super::building_cut::part_chain(s, &part.elements);
                for (el, mass_kg) in super::building_cut_gap::element_masses_from_solid(
                    &part.solid,
                    part.origin_z,
                    &chain,
                ) {
                    if mass_kg > 0.0 {
                        s.restore_member_mass(el, mass_kg);
                    }
                }
            }
        }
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
        // The sliding-pair gate's partners come back with the save (`HTID`,
        // additive under save 38): a hot pair that still touches keeps its dissipated work in
        // the surfaces until the pair separates, exactly as uninterrupted.
        let partners: Vec<(u32, Vec<u32>)> = save
            .slid_partners
            .iter()
            .filter(|(id, _)| this.solids.bodies.contains_key(&EntityId(*id)))
            .cloned()
            .collect();
        this.heat_live.inward.restore_partners(partners);
        // Bench vices back on their benches (`VICE`, version 41): gripped and wound as saved.
        this.restore_vices(save.vices);
        this
    }
}
