//! A planet in the physics world: its terrain as ground, its gravity in its rotating frame.
//!
//! The physics world runs in the planet's frame (centre at the origin, rotation about +Y):
//! the terrain stands still in it, and gravity includes the centrifugal and Coriolis
//! accelerations of that frame (`creeer_physics::gravity`). The terrain's sea level is the
//! equipotential of the same field (`creeer_terrain::datum`), so level ground is level for
//! the physics too.

use creeer_math::glam::DVec3;
use creeer_physics::gravity::PlanetGravity;
use creeer_physics::world::ground::Ground;
use creeer_physics::world::surface::Surface;
use creeer_terrain::{Planet, Terrain};
use std::sync::Arc;

/// The planet's gravity as seen from its rotating frame.
pub fn planet_gravity(planet: &Planet) -> PlanetGravity {
    PlanetGravity::planet(planet.mu, DVec3::Y * planet.angular_speed())
}

/// A planet's terrain as the physics world's ground (edits included).
#[derive(Clone, Debug)]
pub struct TerrainGround(pub Arc<Terrain>);

impl Ground for TerrainGround {
    fn density_gradient(&self, p: DVec3) -> (f64, DVec3) {
        self.0.density_gradient(p)
    }

    /// The rock under `p` (`Terrain::rock_under`) as a surface: its Young's modulus and
    /// Poisson's ratio from its data, the usual edge radius. Soil presses as soil (about
    /// 10 MPa), not as the concrete every contact with the ground was before (G2P P1).
    fn surface(&self, p: DVec3) -> Option<Surface> {
        let rock = self.0.rock_under(p)?;
        let rock = self.0.planet().geology.rocks.rocks.get(usize::from(rock))?;
        Some(Surface::new(rock.youngs_modulus, rock.poisson_ratio))
    }
}
