//! The rock the ground is made of where something presses on it (G2P P1): what a contact with
//! the ground is made of, its elasticity from the rock's data (`geology/rocks.rs`). A log on
//! the forest floor presses on soil, not on concrete: with every contact made of concrete
//! (30 GPa) a 12-sided trunk on a rounded crease rocked for seconds as on a stone floor
//! (ADR-0005, "Measured in G2P P1").
//!
//! Asked for at every contact with the ground in every step, so it is cheap: a filled edit's
//! rock is found among the edits near the point (as the meshes find it), and the generated
//! rock is kept per cell of [`CELL`] metres for each terrain (it never changes). A cell's rock
//! is the one at its centre, whatever point asked first: detection runs in parallel, each
//! thread with its own cells, and every thread must find the same rock.

use crate::edits::{Edit, Edits};
use crate::geology::Geology;
use crate::terrain::{Terrain, natural_slope};
use creeer_math::glam::DVec3;
use std::cell::RefCell;
use std::collections::HashMap;

/// The side of a cell the generated rock is kept for (m): finer than the soil's patches and
/// the layers' boundaries are drawn at (the meshes take their rock per 12.5 cm vertex).
pub const CELL: f64 = 0.1;

/// How far under the surface the rock is taken (m): a contact's point lies on the surface,
/// where the density is nought and neither ground nor air.
const UNDER: f64 = 0.02;

/// Cells kept on a thread before they are forgotten (each a few bytes).
const MOST_CELLS: usize = 1 << 16;

thread_local! {
    /// The generated rock per cell: (terrain id, cell) → rock.
    static CELLS: RefCell<HashMap<(u64, [i64; 3]), u16>> = RefCell::new(HashMap::new());
}

impl Terrain {
    /// The rock (material id) under the ground's surface point `p`: a filled edit's, where one
    /// fills just under it, else the generated rock of the cell there; `None` where there is
    /// no ground (at the planet's centre).
    pub fn rock_under(&self, p: DVec3) -> Option<u16> {
        let (density, gradient) = self.density_gradient(p);
        let n = gradient.normalize_or_zero();
        if n == DVec3::ZERO {
            return None;
        }
        let q = p - n * (density + UNDER);
        let filled = self.with_edits(|edits| {
            let near: Vec<Edit> = edits.near(q).copied().collect();
            Edits::material(&near, q, 0.0)
        });
        if filled.is_some() {
            return filled;
        }
        #[allow(clippy::cast_possible_truncation)] // a planet's cells fit an i64
        let cell = (q / CELL).floor().to_array().map(|c| c as i64);
        let key = (self.id(), cell);
        if let Some(rock) = CELLS.with(|cells| cells.borrow().get(&key).copied()) {
            return Some(rock);
        }
        #[allow(clippy::cast_precision_loss)] // a planet's cells fit an f64
        let centre = DVec3::from_array(cell.map(|c| (c as f64 + 0.5) * CELL));
        let rock = self.generated_rock(centre);
        CELLS.with(|cells| {
            let mut cells = cells.borrow_mut();
            if cells.len() >= MOST_CELLS {
                cells.clear();
            }
            cells.insert(key, rock);
        });
        Some(rock)
    }

    /// The generator's rock at `p`, as [`Terrain::rock_at`] and the meshes take it (no soil
    /// on steep natural slopes): by its depth under the generated surface, so the floor of a
    /// hole dug through the soil is what lies there.
    fn generated_rock(&self, p: DVec3) -> u16 {
        let planet = self.planet();
        let slope = natural_slope(&planet.datum, &mut self.heights().sampler(1.0), p);
        let cover = Geology::cover_on_slope(slope);
        let geology = &planet.geology;
        let deposits = geology.deposits_near(p, 0.0);
        geology
            .sample(p, self.surface_height(p), &deposits, cover)
            .rock
    }
}
