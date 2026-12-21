//! The woodworking clearing (G3.3): the settled carving bench (`cog.rs`) with hand tools and
//! raw spruce laid on the ground beside it, for `creeer_client --woodworking-preview`.
//! Staging only: every tool is its recipe's and every piece of wood plain matter, lying where
//! it can be picked up. Nothing is held, joined or shaped beforehand.

use super::cog::{CogSite, cog_world};
use crate::ServerWorld;
use crate::world::sawmill_preview::stage::{frame_quat, solid_box, tool_item};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_sim::solid::FaceSurface;
use creeer_terrain::Terrain;
use std::sync::Arc;

/// The hand tools laid out, and where (m east and north of the bench's middle).
const TOOLS: &[(&str, f64, f64)] = &[
    ("bow_saw", 1.15, 0.35),
    ("frame_saw", 1.15, -0.05),
    ("broad_axe", 1.15, -0.45),
    ("drawknife", 1.15, -0.80),
    ("maul", 1.95, 0.35),
    ("brace", 1.95, -0.10),
    ("scribe", 1.95, -0.45),
    ("scaling_wedge", 1.95, -0.80),
];

/// The spruce laid out: its size (m; its length north) and where.
const STOCK: &[(DVec3, f64, f64)] = &[
    (DVec3::new(0.14, 0.14, 0.90), -1.10, -0.10),
    (DVec3::new(0.10, 0.08, 0.80), -1.40, -0.10),
    (DVec3::new(0.20, 0.03, 0.80), -1.70, -0.10),
    (DVec3::new(0.20, 0.03, 0.80), -2.00, -0.10),
];

/// Where the clearing's things are.
#[derive(Clone, Debug, PartialEq)]
pub struct WoodworkingSite {
    pub cog: CogSite,
    pub tools: Vec<(&'static str, EntityId)>,
    pub stock: Vec<EntityId>,
}

/// The carving bench's world with tools and stock beside it, settled.
pub fn woodworking_world(terrain: Arc<Terrain>) -> (ServerWorld, WoodworkingSite) {
    let (mut w, cog) = cog_world(terrain);
    let up = cog.up();
    let turn = frame_quat(cog.east, up, cog.north);
    let tools = TOOLS
        .iter()
        .map(|&(name, x, z)| {
            let ground = w.ground_under(cog.at(x, 0.0, z));
            let id = tool_item(&mut w, name, (ground, cog.east, up), (0.0, 0.0), turn);
            (name, id)
        })
        .collect();
    let stock = STOCK
        .iter()
        .map(|&(size, x, z)| {
            // Clear of the highest ground under it.
            let rise = [-0.5, 0.0, 0.5]
                .iter()
                .flat_map(|a| [-0.5, 0.5].map(|b| (a * size.z, b * size.x)))
                .map(|(dz, dx)| {
                    let p = cog.at(x + dx, 0.0, z + dz);
                    (w.ground_under(p) - p).dot(up)
                })
                .fold(f64::MIN, f64::max);
            let centre = cog.at(x, rise + 0.5 * size.y + 0.002, z);
            let cut = FaceSurface::CutWood;
            solid_box(&mut w, size, "spruce_c24", cut, centre, turn, false)
        })
        .collect();
    for _ in 0..90 {
        w.step();
    }
    (w, WoodworkingSite { cog, tools, stock })
}

#[cfg(test)]
#[path = "woodworking_tests.rs"]
mod tests;
