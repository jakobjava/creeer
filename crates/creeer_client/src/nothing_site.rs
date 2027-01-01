//! The game begun with nothing (ADR-0170): `creeer_client --from-nothing`. A survival game where
//! the planet's start is, the player on their feet with their clothes on; nothing is staged, all
//! that lies and grows there is the world's own. Unsaved yet, as the staged places are.

use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_server::ServerWorld;
use creeer_server::play::cog::CogSite;
use creeer_server::world::load_terrain;
use creeer_terrain::geology::deposits::tangent_frame;

/// Mid-morning (the sun's height, °): a day's light ahead.
const SUN: f64 = 35.0;

/// The game (with `axe`, their first one lies made before them), the player's first look (towards the sea in the north), and what a script's places
/// are measured from (`app/script.rs`): where they stand.
///
/// # Errors
/// If the planet or its start cannot be loaded.
pub fn view(axe: bool) -> Result<(PlanetView, Camera, CogSite), String> {
    let data = crate::content::data();
    let planet = crate::planet_net::PLANET;
    let terrain = load_terrain(&data, planet)?;
    let world = if axe {
        ServerWorld::beginning_with_axe(data, terrain, planet)?
    } else {
        ServerWorld::beginning(data, terrain, planet)?
    };
    let feet: DVec3 = world.spawn();
    let up = feet.normalize();
    let mut view = PlanetView::hosting(world)?;
    view.walking = true;
    view.first_person = true;
    view.day_fraction = crate::planet_shot::day_for_sun(&view, up, SUN);
    let eye = creeer_sim::reach::eye(feet + up * creeer_sim::character::heights().0, up);
    let (east, north) = tangent_frame(up);
    let camera = crate::planet_camera::place(eye, (north - up * 0.15).normalize());
    let site = CogSite {
        bench: EntityId(0),
        slab: EntityId(0),
        holdfast: EntityId(0),
        ground: feet,
        east,
        north,
    };
    Ok((view, camera, site))
}
