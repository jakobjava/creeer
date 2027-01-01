//! The authoritative world: bodies on a planet's terrain; the server checks requests (plan.md §1).
use crate::things::{frame, upright};
use creeer_core::profile;
use creeer_data::Data;
use creeer_materials::species::SpeciesTable;
use creeer_math::glam::DVec3;
use creeer_net::channel::TICK_RATE;
use creeer_net::entity::EntityId;
use creeer_net::message::{AvatarInput, Command};
use creeer_physics::world::{Body, World, shape::Shape};
use creeer_sim::surroundings::Surroundings;
use creeer_sim::{TerrainGround, character, planet_gravity};
use creeer_terrain::edits::{Brush, Edit, Edits};
use creeer_terrain::{Planet, Terrain};
use std::{collections::HashMap, sync::Arc};
pub const DT: f64 = 1.0 / TICK_RATE as f64;
pub const REACH: f64 = 500.0; // how far from a player's avatar a command may act (m)
pub const MOST_BRUSH: f64 = creeer_terrain::edits::MAX_BRUSH_RADIUS; // largest brush radius (m): the edit log's own limit
pub const MOST_TUNNEL: f64 = creeer_terrain::edits::MAX_TUNNEL_LENGTH; // longest tunnel an edit may bore (m)
pub use boot::load_terrain;
#[derive(Debug)]
pub struct ServerWorld {
    /// The data packs (clients must have the same) and the terrain.
    pub data: Arc<Data>,
    pub terrain: Arc<Terrain>,
    pub world: World,
    pub planet: String,
    pub tick: u64,
    ids: Vec<EntityId>, // per body: its id
    players: Vec<Option<String>>,
    index: HashMap<EntityId, usize>,
    next_id: u32,
    spawn: DVec3,
    surroundings: Surroundings,
    parked: creeer_sim::lod::Parked<regions::Tag>,
    returning: std::collections::VecDeque<(Body, regions::Tag)>,
    machines: Vec<machines::Placed>,
    next_machine: u32,
    reactions: Vec<character::Reaction>,
    people: std::collections::BTreeMap<EntityId, people::Person>,
    changed: Vec<EntityId>,
    in_other_hands: Vec<EntityId>, // or fast, or freed: of the same shape (ADR-0167)
    glows: glows::Glows,           // as told (ADR-0169)
    structural: solid_tick::StructuralTickState,
    ages: ageing::Ages, // every entity's age (G1.3c)
    looks: std::collections::BTreeMap<String, creeer_net::entity::Look>,
    tools: Vec<creeer_sim::tools::Recipe>,
    history: history::History,
    /// The swings on their way this tick (G1.4e, `strikes.rs`), and what each player carries (G1.4f, `carry.rs`).
    swings: Vec<strikes::Swinging>,
    started: Vec<(EntityId, u64)>,
    blows: Vec<strikes::Blow>,
    misses: Vec<strikes::Miss>,
    reports: Vec<strikes::Report>,
    sparks: Vec<strikes::SparkBurst>,
    carrying: std::collections::BTreeMap<EntityId, carry::Carry>,
    /// Who still has in their body what they let go of, and what (`parting.rs`; not saved: seen
    /// anew when loaded).
    parting: std::collections::BTreeSet<(EntityId, EntityId)>,
    steadied: steadying::Steadying, // by free hands (ADR-0128)
    vices: vice::Vices,             // on benches (ADR-0149)
    /// The bodies that are items, and what each player carries (G1.6a, `items.rs`).
    items: items::Items,
    trees: trees::Trees, // its trees (G1.7); then editable solids (ADR-0046), dug (G1.5), built (G2.3)
    solids: solids::Solids,
    digging: digging::Digging,
    building: building::Building,
    mech: mech::MechState,
    watch: site::Watch,
    chambers: Vec<chamber::Assembly>,
    /// Creative/test server ([`REACH`]): free drop/dig within 500 m; others only what they reach.
    pub creative: bool,
    hot: hot_site_discover::HotSites,
    streams: Vec<creeer_net::message::Pouring>, // what runs out of vessels now (ADR-0168)
    vessels: glows::Vessels,                    // as last told
    spilling: Vec<pour_spill::Spill>,           // and what of it has missed and still runs
    casts: hot_site_cast::Castings,             // mould-pool freeze nodes (G3.2 S6)
    heat_live: heat_live::HeatLive,
    embers: ignition::EmberStates,
    drag_sessions: drag::DragSessions,
    strokes: stroke::Seats,
    bores: bore::Bores,
    pared: std::collections::BTreeMap<EntityId, pare::Pared>,
    peelings: std::collections::BTreeMap<EntityId, peel::Peeling>,
    sleeping: std::collections::BTreeMap<EntityId, f64>,
}
mod ageing;
#[cfg(test)]
mod ageing_tests;
mod apart;
pub mod beginning;
#[cfg(test)]
mod bench_contract_tests;
#[cfg(test)]
mod bench_holding_tests;
mod bench_stance;
#[cfg(test)]
#[path = "world/bench_tests.rs"]
mod bench_tests;
mod boot;
mod bore;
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
#[cfg(test)]
mod compound_bench_tests;
#[cfg(test)]
mod compound_commit_tests;
#[cfg(test)]
mod compound_registry_tests;
mod contact_standing;
mod contact_work;
#[cfg(test)]
mod contact_work_flake_tests;
#[cfg(test)]
mod contact_work_peel_tests;
#[cfg(test)]
mod contact_work_peel_tests2;
#[cfg(test)]
mod contact_work_tests;
mod courses;
mod digging;
mod drag;
mod drag_rotary;
#[cfg(test)]
mod drag_tests;
mod drawn_on;
mod felling;
pub mod forge_preview;
#[cfg(test)]
mod forge_preview_tests;
mod friction_heat;
mod glows;
mod grip_told;
#[cfg(test)]
mod grip_told_tests;
mod hands;
mod heat_live;
#[cfg(test)]
mod heat_live_bellows_tests;
#[cfg(test)]
mod heat_live_bellows_tests2;
mod heat_live_board;
mod heat_live_enclosure;
mod heat_live_form;
mod heat_live_shaft;
#[cfg(test)]
mod heat_live_tests;
#[cfg(test)]
mod heat_live_tests2;
pub mod heat_scene;
mod holes;
#[cfg(test)]
mod hot_perf_tests;
mod hot_site;
mod hot_site_build;
mod hot_site_cast;
mod hot_site_charge;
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
mod hot_site_state;
mod hot_site_sync;
mod hot_site_takein;
#[cfg(test)]
mod hot_work_tests;
mod ids;
mod ignition;
pub(crate) mod item_bodies;
mod items;
#[cfg(test)]
mod items_tests;
mod knock;
mod laid;
#[cfg(test)]
mod laying_tests;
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
#[cfg(test)]
mod measured_gear_tests3;
mod mech;
mod mech_blade;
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
#[cfg(test)]
mod mech_saw_tests3;
mod mech_showcase;
mod mech_step;
#[cfg(test)]
mod mech_tests;
#[cfg(test)]
mod mech_tests2;
mod nailing;
mod on_shaft;
mod other_hand;
mod pare;
mod parting;
mod peel;
pub mod people;
mod persist;
mod persist_save;
mod posts;
mod pour;
mod pour_geo;
mod pour_spill;
#[cfg(test)]
mod raising_tests;
pub mod reach;
mod regions;
#[cfg(test)]
mod rim_tests;
#[cfg(test)]
#[path = "world/rotary_drag_tests.rs"]
mod rotary_drag_tests;
mod rub;
pub mod sawmill_preview;
#[cfg(test)]
mod sawmill_preview_tests;
#[cfg(test)]
mod sawmill_preview_tests2;
mod server_world;
pub mod site;
mod sleep_skip;
mod sleep_skip_step;
#[cfg(test)]
mod sleep_skip_tests;
mod solid_tick;
#[cfg(test)]
mod solid_tick_wind_tests;
#[cfg(test)]
mod solid_wire_tests;
mod solids;
mod solids_sever;
#[cfg(test)]
mod solids_sever_load_tests;
#[cfg(test)]
mod solids_sever_tests;
mod spawn;
#[cfg(test)]
mod spawn_walk_tests;
pub mod steadying;
mod stem_sever;
mod step;
#[cfg(test)]
mod strike_aim_tests;
#[cfg(test)]
mod strike_height_tests;
mod strikes;
mod stroke;
#[cfg(test)]
mod stump_tests;
mod survival;
#[cfg(test)]
mod survival_tests;
mod swing_way;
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
#[cfg(test)]
mod transfer_tests;
#[cfg(test)]
mod transfer_tests2;
#[cfg(test)]
mod transfer_tests3;
mod tree_joints;
#[cfg(test)]
mod tree_joints_tests;
mod tree_stem;
pub mod trees;
#[cfg(test)]
mod trees_collision_tests;
mod trees_junction;
mod trees_rooted;
mod trees_rooted_body;
#[cfg(test)]
mod trees_rooted_tests;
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
#[cfg(test)]
mod trees_tests_g;
mod trees_told;
mod twist;
mod unbuilding;
mod vice;
pub use {ageing::Ages, regions::Tag, spawn::spawn_point};
use {commands::kept, spawn::ground_under};
#[cfg(test)]
mod bench_cost_tests;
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
mod struck_bench_tests;
#[cfg(test)]
pub(crate) mod tests;
