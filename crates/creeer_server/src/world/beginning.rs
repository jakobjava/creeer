//! A game begun with nothing (ADR-0170): survival, at the place the planet's own file names for it
//! (`planets/<planet>_start.ron`), where the first tools can be made of what lies about.

use super::{ServerWorld, spawn};
use creeer_data::Data;
use creeer_math::glam::DVec3;
use creeer_sim::items::{Assembly, Edge, Form, Item, Piece};
use creeer_sim::making;
use creeer_sim::trees::Forest;
use creeer_terrain::Terrain;
use std::sync::Arc;

/// The clearing about the spawn, where no tree stands (m): the play scenes (within 11 m of it) keep
/// their ground.
const SPAWN_CLEARING: f64 = 30.0;
/// The clearing where a game with nothing begins (m): nobody starts inside a trunk.
const START_CLEARING: f64 = 14.0;

/// The axe the start's own stones, branches and bark make: an andesite cobble with a flake struck
/// off it, lashed to a dead spruce branch.
pub(crate) fn found_axe() -> Result<Assembly, String> {
    let haft = Form::Rod {
        radius: 0.017,
        length: 0.6,
    };
    let stone = DVec3::new(0.112, 0.064, 0.053);
    let mut head = Piece::solid("andesite", 2600.0, Form::Lump { size: stone });
    head.edge = Some(Edge {
        angle: making::CORE_ANGLE,
        length: 0.03,
        radius: 5e-5,
    });
    let bast = Form::Block {
        size: DVec3::new(0.7, 0.025, 0.008),
    };
    making::bind(
        Piece::solid("spruce_c24", 420.0, haft),
        head,
        Piece::solid("spruce_bast", 600.0, bast),
        20e6,
        0.4,
    )
}

/// The place the packs name for a start on `planet` (`"planets/home.ron"`): the ground there, or
/// nothing if they name none.
fn place(data: &Data, terrain: &Terrain, planet: &str) -> Result<Option<DVec3>, String> {
    let Some(up) = creeer_sim::start::direction(data, planet)? else {
        return Ok(None);
    };
    let high = terrain.planet().radius + terrain.surface_height(up) + 20.0;
    Ok(Some(spawn::ground_under(terrain, up * high)))
}

/// The packs' forest on `planet`, with the clearings players first stand in: the scenes' about the
/// spawn, and a small one where a game with nothing begins. Server and client make the same.
///
/// # Errors
/// If a species or the start's file does not load.
pub fn forest(data: &Data, terrain: &Terrain, planet: &str) -> Result<Forest, String> {
    let forest = Forest::from_data(data, terrain)?
        .with_clearing(spawn::spawn_point(terrain), SPAWN_CLEARING);
    Ok(match place(data, terrain, planet)? {
        Some(at) => forest.with_clearing(at, START_CLEARING),
        None => forest,
    })
}

impl ServerWorld {
    /// This world for players who begin with nothing but their clothes: no kit, no jetpack, and
    /// they stand where the planet's start is.
    ///
    /// # Errors
    /// If the planet's start file does not parse.
    pub fn with_nothing(mut self) -> Result<Self, String> {
        self.creative = false;
        if let Some(at) = place(&self.data, &self.terrain, &self.planet)? {
            self.set_spawn(at);
        }
        Ok(self)
    }

    /// A new world on `terrain` for players who begin with nothing.
    ///
    /// # Errors
    /// As [`Self::with_nothing`].
    pub fn beginning(data: Arc<Data>, terrain: Arc<Terrain>, planet: &str) -> Result<Self, String> {
        Self::new(data, terrain, planet).with_nothing()
    }

    /// As [`Self::beginning`], a step further on: an axe lies before the player as they would
    /// have bound it there, a struck stone lashed with bast to a fallen branch.
    ///
    /// # Errors
    /// As [`Self::with_nothing`].
    pub fn beginning_with_axe(
        data: Arc<Data>,
        terrain: Arc<Terrain>,
        planet: &str,
    ) -> Result<Self, String> {
        let mut world = Self::beginning(data, terrain, planet)?;
        let feet = world.spawn();
        let (_, north) = creeer_terrain::geology::deposits::tangent_frame(feet.normalize());
        let at = feet + north * 1.0 + feet.normalize() * 0.15;
        world.add_item(Item::Made(Box::new(found_axe()?)), at, true);
        Ok(world)
    }
}
