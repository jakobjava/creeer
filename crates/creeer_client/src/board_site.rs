//! One board as a game (docs/milestones/one-board-plan.md): `creeer_client --board`. The player
//! stands before the board's free end with a saw, a marking point and a knife on the bench. With
//! `--drawing` a wide blank lies there, to cut a drawn part from (ADR-0148). Unsaved.

use crate::planet_view::PlanetView;
use creeer_render::Camera;
use creeer_server::play::cog::CogSite;
use creeer_server::play::one_board::{
    BLANK, BLANK_MIDDLE, BOARD, MIDDLE, blank_world, board_world,
};
use creeer_server::world::load_terrain;

/// Where the player stands (m along the bench, and before its middle).
const STAND: (f64, f64) = (0.35, -0.70);

/// The bench hosted in this process, the player before it, and the camera at their eyes.
///
/// # Errors
/// If the planet cannot be loaded or hosted.
pub fn view(drawing: bool) -> Result<(PlanetView, CogSite, Camera), String> {
    let data = crate::content::data();
    let terrain = load_terrain(&data, crate::planet_net::PLANET)?;
    let (size, middle, stage) = if drawing {
        (BLANK, BLANK_MIDDLE, blank_world(terrain))
    } else {
        (BOARD, MIDDLE, board_world(terrain))
    };
    let (mut world, site) = stage;
    let cog = site.cog;
    let up = cog.up();
    let feet = world.ground_under(cog.at(STAND.0, 0.0, STAND.1));
    world.set_spawn(feet);
    let mut view = crate::cog_site::hosted(world, &cog)?;
    let eye = creeer_sim::reach::eye(feet + up * creeer_sim::character::heights().0, up);
    let top = creeer_building::bench::TOP_HEIGHT + size.y;
    let to = cog.at(middle.0, top, middle.1) - eye;
    let camera = crate::planet_camera::place(eye, to.normalize());
    view.draft.pad.turn_to_part();
    Ok((view, cog, camera))
}
