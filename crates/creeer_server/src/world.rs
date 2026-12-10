//! The authoritative world: the physics world on a planet's terrain, every body in it an
//! entity with an id that clients know it by, and what players may ask of it. The server
//! checks what it is asked (plan.md §1): sandbox commands are a creative server's alone and
//! act only within [`REACH`] of the asking player's avatar (`reach.rs`), a brush is no larger
//! than a tool makes one, and nothing is placed at a point that is not finite.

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
/// The largest brush radius an edit may have (m): the terrain edit log's own limit, so
/// decoding and this check refuse exactly the same brushes.
pub const MOST_BRUSH: f64 = creeer_terrain::edits::MAX_BRUSH_RADIUS;
/// The longest tunnel an edit may bore (m) (likewise the log's limit).
pub const MOST_TUNNEL: f64 = creeer_terrain::edits::MAX_TUNNEL_LENGTH;

/// A planet's terrain from its file `planet` in the packs `data` (`"planets/home.ron"`).
///
/// # Errors
/// If the file is not there or is not a valid planet.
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
    /// For each body of `world`: its id, and the player whose avatar it is.
    ids: Vec<EntityId>,
    players: Vec<Option<String>>,
    index: HashMap<EntityId, usize>,
    next_id: u32,
    /// Where avatars first appear: on land, on the ground.
    spawn: DVec3,
    /// The planet's air and sea on its bodies (F6.6), characters too (G1.2: their players'
    /// machines predict them in the same).
    surroundings: Surroundings,
    /// Resting islands far from every player (F7.2, `creeer_sim::lod`).
    parked: creeer_sim::lod::Parked<regions::Tag>,
    /// Parked bodies found near a player, on their way back (a few each tick).
    returning: std::collections::VecDeque<(Body, regions::Tag)>,
    /// Its machines (F7.4), and the next id for one.
    machines: Vec<machines::Placed>,
    next_machine: u32,
    /// The characters' legs' reactions on what they stand on, for this step alone
    /// (`creeer_sim::character::release`).
    reactions: Vec<character::Reaction>,
    /// The players' characters as people (G1.2d), by their avatars, and the entities that
    /// became something else since the sessions were last told (`people.rs`).
    people: std::collections::BTreeMap<EntityId, people::Person>,
    changed: Vec<EntityId>,
    /// Every entity's age (G1.3c, `ageing.rs`).
    ages: ageing::Ages,
    /// How each player's character looks, by name (G1.3e, `looks.rs`).
    looks: std::collections::BTreeMap<String, creeer_net::entity::Look>,
    /// The hand tools (G1.4c, the packs' `tools.ron`), and the one each player holds, by name.
    tools: Vec<creeer_sim::tools::Tool>,
    wields: std::collections::BTreeMap<String, u8>,
    /// Where the bodies near players were, for what they reach for (G1.4d, `reach.rs`).
    history: history::History,
    /// The swings on their way, those begun since the sessions were told, this tick's blows
    /// (G1.4e, `strikes.rs`), and what each player carries, by avatar (G1.4f, `carry.rs`).
    swings: Vec<strikes::Swinging>,
    started: Vec<(EntityId, u64)>,
    blows: Vec<strikes::Blow>,
    misses: Vec<strikes::Miss>,
    reports: Vec<strikes::Report>,
    carrying: std::collections::BTreeMap<EntityId, carry::Carry>,
    /// The bodies that are items, and what each player carries (G1.6a, `items.rs`).
    items: items::Items,
    /// Its trees (G1.7), editable solids (ADR-0046), what was dug (G1.5), built (G2.3) and
    /// failed (G2.11, `site_watch.rs`).
    trees: trees::Trees,
    solids: solids::Solids,
    digging: digging::Digging,
    building: building::Building,
    mech: mech::MechState,
    watch: site::Watch,
    /// A creative (or test) server: its players may drop crates, frames and machines and dig
    /// and fill anywhere within 500 m ([`REACH`]); on others, only what they reach (G1.4d).
    pub creative: bool,
}

impl ServerWorld {
    /// A new world on `terrain` (the planet of data file `planet`), with nothing on it.
    pub fn new(data: Arc<Data>, terrain: Arc<Terrain>, planet: &str) -> Self {
        let mut world = World::new(DT);
        world.planet = Some(planet_gravity(terrain.planet()));
        // Ground friction is tagged in `with` once the densities load.
        Self::with(data, terrain, world, planet.to_owned(), 0)
    }

    fn with(
        data: Arc<Data>,
        terrain: Arc<Terrain>,
        mut world: World,
        planet: String,
        tick: u64,
    ) -> Self {
        world.ground = Some(Arc::new(TerrainGround(Arc::clone(&terrain))));
        let spawn = spawn_point(&terrain);
        let species = SpeciesTable::from_data(&data).expect("the packs' species load");
        let surroundings = Surroundings::of(terrain.planet(), &species)
            .expect("the planet's air is of known gases");
        let tools = creeer_sim::tools::Tool::all(&data).unwrap_or_default();
        let items = items::Items::from_data(&data, &terrain);
        persist::tag_ground(&mut world, items.densities.as_ref());
        let trees = trees::Trees::from_data(&data, &terrain, spawn);
        let building = building::Building::from_data(&data);
        Self {
            data,
            terrain,
            world,
            planet,
            tick,
            ids: Vec::new(),
            players: Vec::new(),
            index: HashMap::new(),
            next_id: 1,
            spawn,
            surroundings,
            parked: creeer_sim::lod::Parked::default(),
            returning: std::collections::VecDeque::new(),
            machines: Vec::new(),
            next_machine: 1,
            reactions: Vec::new(),
            people: std::collections::BTreeMap::new(),
            changed: Vec::new(),
            ages: ageing::Ages::default(),
            looks: std::collections::BTreeMap::new(),
            tools,
            wields: std::collections::BTreeMap::new(),
            history: history::History::default(),
            swings: Vec::new(),
            started: Vec::new(),
            blows: Vec::new(),
            misses: Vec::new(),
            reports: Vec::new(),
            carrying: std::collections::BTreeMap::new(),
            items,
            trees,
            solids: solids::Solids::default(),
            digging: digging::Digging::default(),
            building,
            mech: mech::MechState::new(),
            watch: site::Watch::default(),
            creative: false,
        }
    }

    fn reindex(&mut self) {
        self.index = self
            .ids
            .iter()
            .enumerate()
            .map(|(i, id)| (*id, i))
            .collect();
    }

    /// The body of entity `id`, by index.
    pub fn index(&self, id: EntityId) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// The entities, in the order of the world's bodies.
    pub fn ids(&self) -> &[EntityId] {
        &self.ids
    }

    /// The player whose avatar body `index` is.
    pub fn player(&self, index: usize) -> Option<&str> {
        self.players[index].as_deref()
    }

    /// The point of the ground under (or over) `p`, along the vertical.
    pub fn ground_under(&self, p: DVec3) -> DVec3 {
        ground_under(&self.terrain, p)
    }

    /// Every avatar.
    pub fn avatars(&self) -> Vec<EntityId> {
        self.ids
            .iter()
            .zip(&self.players)
            .filter(|(_, p)| p.is_some())
            .map(|(id, _)| *id)
            .collect()
    }
    /// Where avatars first appear.
    pub fn spawn(&self) -> DVec3 {
        self.spawn
    }

    /// Adds `body` (lifted clear of the ground), the avatar of `player` if any; returns its id.
    pub fn add_body(&mut self, body: Body, player: Option<String>) -> EntityId {
        self.add(body, player)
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

    fn add_unlifted_as(&mut self, body: Body, player: Option<String>) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        let idx = self.ids.len();
        self.world.add(body);
        self.index.insert(id, idx);
        self.ids.push(id);
        if player.is_some() {
            self.people.insert(id, people::Person::default());
            // Avatars are predicted without Surroundings; spare them from ambient wind drift.
            self.surroundings.spare(idx);
        }
        self.players.push(player);
        id
    }

    /// `player`'s avatar: the one they left, or a new one at the spawn point.
    pub fn avatar_of(&mut self, player: &str) -> EntityId {
        // Its look, chosen once (G1.3e).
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
            character::steer(&mut self.world, i, act, (up, water), &mut self.reactions);
        }
    }
}

mod ageing;
#[cfg(test)]
mod ageing_tests;
mod apart;
mod building;
mod building_parts;
#[cfg(test)]
mod building_tests;
mod carry;
mod commands;
mod contact_work;
#[cfg(test)]
mod contact_work_tests;
mod courses;
mod digging;
mod felling;
mod grip_told;
#[cfg(test)]
mod grip_told_tests;
mod hands;
mod holes;
mod item_bodies;
mod items;
#[cfg(test)]
mod items_tests;
mod laid;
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
pub(crate) mod making;
#[cfg(test)]
mod making_tests;
mod mech;
mod mech_saw;
#[cfg(test)]
mod mech_saw_tests;
mod mech_showcase;
#[cfg(test)]
mod mech_tests;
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
pub mod site;
#[cfg(test)]
mod solid_wire_tests;
mod solids;
mod spawn;
mod step;
pub mod strikes;
mod survival;
#[cfg(test)]
mod survival_tests;
mod tacking;
#[cfg(test)]
mod tacking_tests;
mod tree_joints;
#[cfg(test)]
mod tree_joints_tests;
pub mod trees;
#[cfg(test)]
mod trees_tests;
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
