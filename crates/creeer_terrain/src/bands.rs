//! The rock each vertex of a chunk shows, and where a dug wall's level bands meet (G2.11 L2).
//!
//! Ground dug below its natural surface shows the rock of its column at its depth: the layers of
//! the planet's geology cut through, as level bands (soil over sandstone at the bridge site's
//! gully). A vertex carries one rock, so a band's edge used to fall between two vertices, and the
//! colours were blended across the one triangle between them. Surface Nets' triangles lean one
//! way and the other from cell to cell, so the edge was drawn as a saw-tooth a cell deep, and on
//! a steep wall, where neighbouring vertices lie at nearly the same depth, as a checker: in the
//! shade of the gully both read as a shadow's edge (found in G2.11 L2, ADR-0040 amended).
//!
//! So a dug vertex near a band's edge (within a cell of it in depth) also tells the rock beyond
//! the edge and how much of it to blend in ([`Bands::beyond`]): a half at the edge, nothing a
//! cell away. The colour drawn is then a smooth function of the depth, which the triangles
//! interpolate faithfully: the edge is a straight band across each cell, soft over two cells
//! (25 cm on the finest level, as soil grades into the rock beneath).

use crate::chunk::ChunkKey;
use crate::datum::Datum;
use crate::edits::{Edit, Edits};
use crate::geology::Geology;
use crate::geology::deposits::Deposit;
use crate::terrain::{Terrain, natural_slope};
use crate::tiles::HeightSampler;
use creeer_math::glam::DVec3;

/// Halvings that find a band's edge: to a thousandth of a cell.
const SEARCH: usize = 10;

/// The rocks a chunk's vertices show.
#[derive(Debug)]
pub struct Bands<'a> {
    geology: &'a Geology,
    datum: Datum,
    sampler: HeightSampler<'a>,
    edits: Vec<Edit>,
    deposits: Vec<Deposit>,
    /// How far a vertex may lie off the natural surface it stands for (m): half a cell.
    tolerance: f64,
    /// The chunk's cell (m): how far from a band's edge its colour blends.
    cell: f64,
}

impl<'a> Bands<'a> {
    /// The rocks of chunk `key` of `terrain`.
    pub fn new(terrain: &'a Terrain, key: ChunkKey) -> Self {
        let geology = &terrain.planet().geology;
        let reach = key.size() * 0.87; // half the chunk's diagonal
        Self {
            geology,
            datum: terrain.planet().datum,
            sampler: terrain.heights().sampler(key.cell_size()),
            edits: crate::chunk::window_edits(&terrain.edit_window(key), key, key.cell_size()),
            deposits: geology.deposits_near(key.center(), reach),
            tolerance: 0.5 * key.cell_size(),
            cell: key.cell_size(),
        }
    }

    /// The rock a vertex at `p` shows: a fill's own; else, on the natural surface (within half a
    /// cell of it), the rock at the surface, the same at every level of detail (a coarse cell is
    /// far thicker than the soil); below it (a wall dug into the ground), the rock at its depth.
    /// (Whether a vertex lay within half a cell of a dig brush decided it before: on a dug rim,
    /// neighbours flipped between soil and rock, a sawtooth of colour; G1.3c.)
    /// A fill's rock at `p`, if it names a rock this planet has (see `Terrain::rock_at`).
    fn fill(&self, p: DVec3) -> Option<u16> {
        Edits::material(&self.edits, p, self.tolerance)
            .filter(|rock| usize::from(*rock) < self.geology.rocks.rocks.len())
    }

    pub fn rock(&mut self, p: DVec3) -> u16 {
        if let Some(rock) = self.fill(p) {
            return rock;
        }
        let up = p.normalize();
        let height = self.sampler.height(p);
        let surface = up * (self.datum.radius(up) + height);
        let at = if surface.length() - p.length() > self.tolerance {
            p
        } else {
            surface
        };
        let slope = natural_slope(&self.datum, &mut self.sampler, p);
        let cover = Geology::cover_on_slope(slope);
        let sample = self.geology.sample(at, height, &self.deposits, cover);
        sample.rock
    }

    /// For a vertex at `p` showing `rock`: if it is dug below the natural surface and a band's
    /// edge lies within a cell of it up or down its column, the rock beyond the nearer edge and
    /// the share of it to blend in (from 0 a cell away to ½ at the edge, so the two sides meet
    /// in the same colour). `None` elsewhere: on natural ground, in a fill, away from edges.
    pub fn beyond(&mut self, p: DVec3, rock: u16) -> Option<(u16, f32)> {
        if self.edits.is_empty() || self.fill(p).is_some() {
            return None;
        }
        let up = p.normalize();
        let natural = up * (self.datum.radius(up) + self.sampler.height(p));
        if natural.length() - p.length() <= self.tolerance {
            return None;
        }
        let mut nearest: Option<(f64, u16)> = None;
        for side in [1.0, -1.0] {
            if self.rock(p + up * (side * self.cell)) == rock {
                continue;
            }
            let (mut near, mut far) = (0.0, self.cell);
            for _ in 0..SEARCH {
                let mid = 0.5 * (near + far);
                if self.rock(p + up * (side * mid)) == rock {
                    near = mid;
                } else {
                    far = mid;
                }
            }
            let edge = 0.5 * (near + far);
            if nearest.is_none_or(|(e, _)| edge < e) {
                nearest = Some((edge, self.rock(p + up * (side * far))));
            }
        }
        #[allow(clippy::cast_possible_truncation)] // a share, 0–½
        nearest.map(|(edge, other)| (other, ((self.cell - edge) / (2.0 * self.cell)) as f32))
    }
}

impl Terrain {
    /// The rocks chunk `key`'s vertices show, and its bands' edges ([`Bands`]).
    pub fn bands(&self, key: ChunkKey) -> Bands<'_> {
        Bands::new(self, key)
    }
}
