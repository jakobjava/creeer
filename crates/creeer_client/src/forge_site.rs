//! The raw-matter G3.3 forge clearing as a game: `creeer_client --forge-preview`.
//! A creative singleplayer game whose world stages `ServerWorld::prepare_forge_preview`:
//! raw hearth stone/clay, charcoal, ore, crucible, moulds, bellows timber/cord/leather/nozzle,
//! striker, chert cobble and dry tinder — zero magic boxes, everything assembled and worked
//! by hand. Unsaved temporary session, matching `--cog` and `--mech`.

use crate::planet_view::PlanetView;
use creeer_render::Camera;
use creeer_server::ServerWorld;
use creeer_server::world::forge_preview::ForgeSite;
use creeer_server::world::load_terrain;

/// Mid-morning sun elevation (deg): crisp shadows across the hearth stones and tools.
const SUN: f64 = 35.0;

/// Launches the raw-matter forge preview clearing on the reference planet.
///
/// # Errors
/// If the planet cannot be loaded or hosted.
pub fn view() -> Result<(PlanetView, ForgeSite), String> {
    let data = crate::content::data();
    let planet = crate::planet_net::PLANET;
    let mut world = ServerWorld::new(
        std::sync::Arc::clone(&data),
        load_terrain(&data, planet)?,
        planet,
    );
    let site = world.prepare_forge_preview();
    let mut view = PlanetView::hosting(world)?;
    view.walking = true;
    view.first_person = true;
    view.day_fraction = crate::planet_shot::day_for_sun(&view, site.ground.normalize(), SUN);
    Ok((view, site))
}

/// First-person camera at the player's standing eyes aiming at the hearth bed.
pub fn camera(site: &ForgeSite) -> Camera {
    let up = site.up();
    let eye = creeer_sim::reach::eye(site.stand + up * creeer_sim::character::heights().0, up);
    let target = site.at(0.0, 0.08, 0.0);
    crate::planet_camera::place(eye, (target - eye).normalize())
}

/// What a script's places are measured from there (`app/script.rs`): the hearth's middle.
pub fn places(site: &ForgeSite) -> creeer_server::play::cog::CogSite {
    creeer_server::play::cog::CogSite {
        bench: site.pad,
        slab: site.pad,
        holdfast: site.pad,
        ground: site.ground,
        east: site.east,
        north: site.north,
    }
}
