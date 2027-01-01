//! World construction (split from `world.rs` for the line limit).

use super::*;

impl ServerWorld {
    /// A new world on `terrain` (the planet of data file `planet`), with nothing on it.
    pub fn new(data: Arc<Data>, terrain: Arc<Terrain>, planet: &str) -> Self {
        let mut world = World::new(DT);
        world.planet = Some(planet_gravity(terrain.planet()));
        // Ground friction is tagged in `with` once the densities load.
        Self::with(data, terrain, world, planet.to_owned(), 0)
    }

    pub(super) fn with(
        data: Arc<Data>,
        terrain: Arc<Terrain>,
        mut world: World,
        planet: String,
        tick: u64,
    ) -> Self {
        world.ground = Some(Arc::new(TerrainGround(Arc::clone(&terrain))));
        let spawn = spawn_point(&terrain);
        let species = SpeciesTable::from_data(&data).expect("the packs' species load");
        // The shipped-species parse the hearth path clones is warmed outside any tick
        // (its ~10 ms parse never lands in a stepped tick; LAWS 11 worst-tick gate).
        let _ = creeer_materials::species::SpeciesTable::reference();
        let surroundings = Surroundings::of(terrain.planet(), &species)
            .expect("the planet's air is of known gases");
        let tools = creeer_sim::tools::Recipe::all(&data).unwrap_or_default();
        let items = items::Items::from_data(&data, &terrain);
        persist::tag_ground(&mut world, items.densities.as_ref());
        let trees = trees::Trees::from_data(&data, &terrain, &planet);
        let building = building::Building::from_data(&data);
        // B1: the reduction table is attempted once, here, reusing
        // the startup species table above — the tick path never
        // parses it (hot_site_registry.rs).
        let mut hot = hot_site_discover::HotSites::default();
        hot.attempt_reduction(
            &data,
            &species,
            items.densities.as_ref().map(|d| d.materials()),
        );
        // S4: shaft parameters likewise, once at construction.
        hot.attempt_shaft(&data, items.densities.as_ref().map(|d| d.materials()));
        let heat_defaults = heat_live_enclosure::HeatDefaults::from_data(&data)
            .expect("the heat defaults row loads");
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
            drag_sessions: drag::DragSessions::new(),
            strokes: stroke::Seats::new(),
            bores: bore::Bores::new(),
            pared: std::collections::BTreeMap::new(),
            peelings: std::collections::BTreeMap::new(),
            spawn,
            surroundings,
            parked: creeer_sim::lod::Parked::default(),
            returning: std::collections::VecDeque::new(),
            machines: Vec::new(),
            next_machine: 1,
            reactions: Vec::new(),
            people: std::collections::BTreeMap::new(),
            changed: Vec::new(),
            in_other_hands: Vec::new(),
            glows: Default::default(),
            structural: super::solid_tick::StructuralTickState::default(),
            ages: ageing::Ages::default(),
            looks: std::collections::BTreeMap::new(),
            tools,
            history: history::History::default(),
            swings: Vec::new(),
            started: Vec::new(),
            blows: Vec::new(),
            misses: Vec::new(),
            reports: Vec::new(),
            sparks: Vec::new(),
            carrying: std::collections::BTreeMap::new(),
            parting: std::collections::BTreeSet::new(),
            steadied: super::steadying::Steadying::default(),
            vices: Vec::new(),
            items,
            trees,
            solids: solids::Solids::default(),
            digging: digging::Digging::default(),
            building,
            mech: mech::MechState::new(),
            watch: site::Watch::default(),
            chambers: Vec::new(),
            creative: false,
            hot,
            streams: Vec::new(),
            vessels: std::collections::BTreeMap::new(),
            spilling: Vec::new(),
            casts: hot_site_cast::Castings::default(),
            heat_live: heat_live::HeatLive::new(heat_defaults),
            embers: Default::default(),
            sleeping: std::collections::BTreeMap::new(),
        }
    }
}

/// A planet's terrain from its file `planet` in the packs `data`; errors if invalid.
pub fn load_terrain(data: &Data, planet: &str) -> Result<Arc<Terrain>, String> {
    let planet = Planet::load(data, planet).map_err(|e| e.to_string())?;
    Ok(Arc::new(Terrain::new(planet)))
}
