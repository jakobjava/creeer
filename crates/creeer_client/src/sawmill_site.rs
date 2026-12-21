//! The G3.3 mechanical sawmill & drivetrain clearing: `creeer_client --sawmill-preview`.
//! A creative singleplayer game whose world stages `ServerWorld::prepare_sawmill_preview`:
//! an anchored built timber frame carrying bearings, horizontal shafts, meshed 24T→8T wooden
//! spur gears, a 2:1 leather belt drive, a hand crank, and a spinning steel circular sawblade
//! (`MechSpec::Saw`, GS-13) beside raw spruce cant blanks, a log billet, a granite block, and
//! hand framing tools — zero magic boxes.

use crate::planet_view::PlanetView;
use creeer_render::Camera;
use creeer_server::ServerWorld;
use creeer_server::world::load_terrain;
use creeer_server::world::sawmill_preview::SawmillSite;

/// Mid-morning sun elevation (deg): crisp shadows across the gears, blade, and timber deck.
const SUN: f64 = 35.0;

/// Launches the mechanical sawmill & drivetrain preview clearing on the reference planet.
///
/// # Errors
/// If the planet cannot be loaded or hosted.
pub fn view() -> Result<(PlanetView, SawmillSite), String> {
    let data = crate::content::data();
    let planet = crate::planet_net::PLANET;
    let mut world = ServerWorld::new(
        std::sync::Arc::clone(&data),
        load_terrain(&data, planet)?,
        planet,
    );
    let site = world.prepare_sawmill_preview();
    let mut view = PlanetView::hosting(world)?;
    view.walking = true;
    view.first_person = true;
    view.day_fraction = crate::planet_shot::day_for_sun(&view, site.ground.normalize(), SUN);
    Ok((view, site))
}

/// First-person camera at the player's standing eyes aiming at the crank, gears, and sawblade.
pub fn camera(site: &SawmillSite) -> Camera {
    let up = site.up();
    let eye = creeer_sim::reach::eye(site.stand + up * creeer_sim::character::heights().0, up);
    let target = site.at(0.08, 0.80, 0.16);
    crate::planet_camera::place(eye, (target - eye).normalize())
}
