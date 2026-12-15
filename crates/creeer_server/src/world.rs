//! The authoritative world: bodies on a planet's terrain; the server checks requests (plan.md §1).
use crate::things::{frame, upright};
use creeer_core::profile;
use creeer_data::Data;
use creeer_materials::species::SpeciesTable;
use creeer_math::glam::DVec3;
use creeer_net::channel::TICK_RATE;
use creeer_net::entity::EntityId;
use creeer_net::message::{AvatarInput, Command};
use creeer_physics::world::shape::Shape;
use creeer_physics::world::{Body, World};
use creeer_sim::surroundings::Surroundings;
use creeer_sim::{TerrainGround, character, planet_gravity};
use creeer_terrain::edits::{Brush, Edit, Edits};
use creeer_terrain::{Planet, Terrain};
use std::{collections::HashMap, sync::Arc};
/// The time step (s).
pub const DT: f64 = 1.0 / TICK_RATE as f64;
/// How far from a player's avatar a command may act (m).
pub const REACH: f64 = 500.0;
/// Largest brush radius (m) an edit may have: the edit log's own limit (terrain crate).
pub const MOST_BRUSH: f64 = creeer_terrain::edits::MAX_BRUSH_RADIUS;
/// The longest tunnel an edit may bore (m) (likewise the log's limit).
pub const MOST_TUNNEL: f64 = creeer_terrain::edits::MAX_TUNNEL_LENGTH;
/// A planet's terrain from its file `planet` in the packs `data` (`"planets/home.ron"`); errors if invalid.
pub fn load_terrain(data: &Data, planet: &str) -> Result<Arc<Terrain>, String> {
    let planet = Planet::load(data, planet).map_err(|e| e.to_string())?;
    Ok(Arc::new(Terrain::new(planet)))
}
/// The world.
#[derive(Debug)]
pub struct ServerWorld {
    /// The data packs the world is made of (clients must have the same).
    pub data: Arc<Data>,
    /// The terrain (its edits are the world's).
    pub terrain: Arc<Terrain>,
    /// The physics world.
    pub world: World,
    /// The planet's data file.
    pub planet: String,
    /// Ticks stepped.
    pub tick: u64,
    /// Per body: its id, and the player whose avatar it is.
    ids: Vec<EntityId>,
    players: Vec<Option<String>>,
    index: HashMap<EntityId, usize>,
    next_id: u32,
    /// Where avatars first appear.
    spawn: DVec3,
    /// The planet's air and sea on its bodies (F6.6), characters too (G1.2).
    surroundings: Surroundings,
    /// Resting islands far from every player (F7.2, `creeer_sim::lod`).
    parked: creeer_sim::lod::Parked<regions::Tag>,
    /// Parked bodies found near a player, on their way back (a few each tick).
    returning: std::collections::VecDeque<(Body, regions::Tag)>,
    /// Its machines (F7.4), and the next id for one.
    machines: Vec<machines::Placed>,
    next_machine: u32,
    /// The characters' legs' reactions this step (`character::release`).
    reactions: Vec<character::Reaction>,
    /// The players' characters as people (G1.2d, `people.rs`).
    people: std::collections::BTreeMap<EntityId, people::Person>,
    changed: Vec<EntityId>,
    /// Every entity's age (G1.3c, `ageing.rs`).
    ages: ageing::Ages,
    /// How each player's character looks, by name (G1.3e, `looks.rs`).
    looks: std::collections::BTreeMap<String, creeer_net::entity::Look>,
    /// The hand-tool spawn recipes (G1.4c, W3-4); a tool in hand is an ordinary carried item.
    tools: Vec<creeer_sim::tools::Recipe>,
    /// Where the bodies near players were, for what they reach for (G1.4d, `reach.rs`).
    history: history::History,
    /// The swings on their way this tick (G1.4e, `strikes.rs`), and what each player carries (G1.4f, `carry.rs`).
    swings: Vec<strikes::Swinging>,
    started: Vec<(EntityId, u64)>,
    blows: Vec<strikes::Blow>,
    misses: Vec<strikes::Miss>,
    reports: Vec<strikes::Report>,
    carrying: std::collections::BTreeMap<EntityId, carry::Carry>,
    /// The bodies that are items, and what each player carries (G1.6a, `items.rs`).
    items: items::Items,
    /// Its trees (G1.7), editable solids (ADR-0046), what was dug (G1.5) and built (G2.3).
    trees: trees::Trees,
    solids: solids::Solids,
    digging: digging::Digging,
    building: building::Building,
    mech: mech::MechState,
    watch: site::Watch,
    /// Chamber assemblies (`world/chamber.rs`); empty until formed.
    chambers: Vec<chamber::Assembly>,
    /// Creative/test server ([`REACH`]): free drop/dig within 500 m; others only what they reach.
    pub creative: bool,
    /// Its hot sites (G3.2 S2/S3, `hot_site.rs`): derived, stepped at 10 Hz.
    hot: hot_site_discover::HotSites,
    casts: hot_site_cast::Castings, // mould-pool freeze nodes (G3.2 S6)
    /// Live heat hooks: shaft routing pending/bindings + live enclosures (derived).
    heat_live: heat_live::HeatLive,
}
impl ServerWorld {
    fn reindex(&mut self) {
        self.index = self
            .ids
            .iter()
            .enumerate()
            .map(|(i, id)| (*id, i))
            .collect();
    }
    fn add(&mut self, body: Body, player: Option<String>) -> EntityId {
        let id = self.add_unlifted_as(body, player);
        let index = self.index(id).expect("just added");
        self.lift_clear(index);
        id
    }
    /// Adds `body` where it is (a load put in the hands passes the body holding it).
    fn add_unlifted(&mut self, body: Body) -> EntityId {
        self.add_unlifted_as(body, None)
    }
    /// Hands out the next id without adding a body (compound pieces still need ids).
    pub(super) fn alloc_id(&mut self) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        id
    }
    /// Adds `body` under pre-allocated `id` (a compound piece root keeps its solid id).
    pub(super) fn add_unlifted_with_id(&mut self, body: Body, id: EntityId) -> EntityId {
        let idx = self.ids.len();
        self.world.add(body);
        self.index.insert(id, idx);
        self.ids.push(id);
        self.players.push(None);
        id
    }
    fn add_unlifted_as(&mut self, body: Body, player: Option<String>) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        let idx = self.ids.len();
        self.world.add(body);
        self.index.insert(id, idx);
        self.ids.push(id);
        if player.is_some() {
            // Avatars are in the air and sea as every body is (ADR-0023).
            self.people.insert(id, people::Person::default());
        }
        self.players.push(player);
        id
    }
    /// `player`'s avatar: the one they left, or a new one at the spawn point (its look chosen once, G1.3e).
    pub fn avatar_of(&mut self, player: &str) -> EntityId {
        self.look_of(player);
        // Parked far away while its player was gone: back with its island.
        self.flush();
        if let Some(key) = self.parked.find(|t| t.player.as_deref() == Some(player)) {
            self.unpark(key);
        }
        if let Some(i) = self
            .players
            .iter()
            .position(|p| p.as_deref() == Some(player))
        {
            return self.ids[i];
        }
        let up = self.spawn.normalize();
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        // Side by side, two metres apart, a little above the ground.
        #[allow(clippy::cast_precision_loss)] // a few
        let along = self.players.iter().flatten().count() as f64 * 2.0;
        let feet = self.ground_under(self.spawn + east * along) + up * 0.05;
        let id = self.add(character::body(feet, up, DT), Some(player.to_owned()));
        self.equip(id);
        id
    }
    /// Steers avatar `id` by `input` for the next step.
    pub fn steer(&mut self, id: EntityId, input: &AvatarInput) {
        // Any movement key leaves the bench stance (then processed normally below).
        if input.walk.length_squared() > 0.0 || input.jump {
            self.clear_stance(id);
        }
        // A fallen character is its ragdoll: there is nothing to steer.
        if self.people.get(&id).is_some_and(people::Person::fallen) {
            return;
        }
        // Where the player steers what the hands hold (G2.10).
        if let Some(c) = self.carrying.get_mut(&id) {
            c.input = input.hold;
        }
        if let Some(i) = self.index(id) {
            let at = self.world.bodies[i].structure.position[0];
            let water = self.surroundings.sea.as_ref().map(|sea| sea.depth(at));
            let up = character::plumb(&self.world, at);
            let act = character::Intent {
                walk: input.walk,
                jump: input.jump,
                thrust: input.thrust,
                load: self.items.load(id),
                stopping: input.stopping,
                // Brace for the hands' pull, anticipated so a sustained push holds its aim.
                brace: self.carrying.get(&id).map_or(DVec3::ZERO, |c| c.pull),
            };
            let p = self.surroundings.pressed_along(i, up);
            character::steer(&mut self.world, i, act, (up, water), p, &mut self.reactions);
        }
    }
}
#[cfg(test)]
mod heat_live_experiment_tests;
mod ageing;
#[cfg(test)]
mod ageing_tests;
mod apart;
#[cfg(test)]
mod bench_contract_tests;
#[cfg(test)]
mod bench_holding_tests;
mod bench_stance;
#[cfg(test)]
#[path = "world/bench_tests.rs"]
mod bench_tests;
mod boot;
mod building;
mod building_cut;
mod building_cut_gap;
#[cfg(test)]
mod building_cut_review_tests;
#[cfg(test)]
mod building_cut_tests;
mod building_part_solid;
mod building_parts;
mod building_section;
#[cfg(test)]
mod building_tests;
mod carry;
mod chamber;
#[cfg(test)]
mod chamber_tests;
#[cfg(test)]
mod chamber_tests2;
mod commands;
mod contact_standing;
mod contact_work;
#[cfg(test)]
mod contact_work_flake_tests;
#[cfg(test)]
mod contact_work_peel_tests;
#[cfg(test)]
mod contact_work_tests;
mod courses;
mod digging;
mod felling;
mod grip_told;
#[cfg(test)]
mod grip_told_tests;
mod hands;
mod heat_live;
mod heat_live_enclosure;
mod heat_live_form;
pub mod heat_scene;
mod holes;
mod hot_site;
mod hot_site_build;
mod hot_site_cast;
mod hot_site_data;
mod hot_site_data_def;
mod hot_site_discover;
mod hot_site_parked;
mod hot_site_reduce;
mod hot_site_reduce_charge;
mod hot_site_registry;
mod hot_site_seat;
mod hot_site_shaft;
mod hot_site_shaft_data;
mod hot_site_shaft_discover;
mod hot_site_shaft_form;
mod hot_site_shaft_reduce;
mod hot_site_shaft_step;
pub(crate) mod item_bodies;
mod items;
#[cfg(test)]
mod items_tests;
mod laid;
mod locked_head;
#[cfg(test)]
mod lod_tests;
pub mod looks;
mod loose;
#[cfg(test)]
mod loose_tests;
#[cfg(test)]
mod machine_tests;
pub mod machines;
#[cfg(test)]
mod made_tools_tests;
#[cfg(test)]
mod made_tools_tests2;
pub(crate) mod making;
#[cfg(test)]
mod making_tests;
#[cfg(test)]
#[path = "world/making_tests2.rs"]
mod making_tests2;
#[cfg(test)]
mod marks_tests;
mod measured_gear;
#[cfg(test)]
mod measured_gear_tests;
#[cfg(test)]
mod measured_gear_tests2;
mod mech;
#[cfg(test)]
mod mech_cam_tests;
#[cfg(test)]
mod mech_powered_tests;
mod mech_samples;
mod mech_saw;
#[cfg(test)]
mod mech_saw_tests;
#[cfg(test)]
mod mech_saw_tests2;
mod mech_showcase;
mod mech_step;
#[cfg(test)]
mod mech_tests;
#[cfg(test)]
mod mech_tests2;
mod nailing;
pub mod people;
mod persist;
mod posts;
#[cfg(test)]
mod raising_tests;
pub mod reach;
mod regions;
#[cfg(test)]
mod rim_tests;
mod server_world;
pub mod site;
#[cfg(test)]
mod solid_wire_tests;
mod solids;
mod solids_sever;
#[cfg(test)]
mod solids_sever_tests;
mod spawn;
mod step;
#[cfg(test)]
mod strike_aim_tests;
#[cfg(test)]
mod strike_height_tests;
pub mod strikes;
mod survival;
#[cfg(test)]
mod survival_tests;
mod tacking;
#[cfg(test)]
mod tacking_tests;
#[cfg(test)]
mod tools_items_tests;
#[cfg(test)]
mod tools_items_tests2;
#[cfg(test)]
mod tools_items_tests3;
#[cfg(test)]
mod tools_items_tests4;
mod tree_joints;
#[cfg(test)]
mod tree_joints_tests;
pub mod trees;
#[cfg(test)]
mod trees_collision_tests;
mod trees_save;
mod trees_sever;
#[cfg(test)]
mod trees_tests;
#[cfg(test)]
mod trees_tests_b;
#[cfg(test)]
mod trees_tests_bench;
#[cfg(test)]
mod trees_tests_c;
#[cfg(test)]
mod trees_tests_d;
#[cfg(test)]
mod trees_tests_e;
#[cfg(test)]
mod trees_tests_f;
mod twist;
mod unbuilding;
pub use {ageing::Ages, regions::Tag, spawn::spawn_point};
use {commands::kept, spawn::ground_under};
#[cfg(test)]
mod carry_tests;
mod history;
#[cfg(test)]
mod looks_tests;
#[cfg(test)]
mod people_tests;
#[cfg(test)]
mod reach_tests;
#[cfg(test)]
mod strike_tests;
#[cfg(test)]
pub(crate) mod tests;
