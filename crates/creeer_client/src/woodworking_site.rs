//! The woodworking clearing as a game (G3.3): `creeer_client --woodworking-preview`. A
//! creative singleplayer game at the carving bench, a gear blank held on it, with hand tools
//! and raw spruce lying beside it (`creeer_server::play::woodworking`). Unsaved, as `--cog` is.

use crate::planet_view::PlanetView;
use creeer_server::play::cog::CogSite;
use creeer_server::play::woodworking::woodworking_world;
use creeer_server::world::load_terrain;

/// Launches the clearing on the reference planet, the player at the bench's front (looking at
/// the blank: `cog_site::camera`).
///
/// # Errors
/// If the planet cannot be loaded or hosted.
pub fn view() -> Result<(PlanetView, CogSite), String> {
    let data = crate::content::data();
    let terrain = load_terrain(&data, crate::planet_net::PLANET)?;
    let (world, site) = woodworking_world(terrain);
    crate::cog_site::start_at_bench(world, site.cog)
}
