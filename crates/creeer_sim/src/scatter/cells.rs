//! The ground's cells (G1.6c, ADR-0029; shared with the forest, G1.7): squares on the
//! cube-sphere's faces, about `cell` metres a side, each surface point in one. What lies or
//! grows in a cell is made from the planet's seed and the cell's key alone, so every machine
//! makes the same.

use super::Rng;
use creeer_math::glam::DVec3;
use creeer_terrain::Terrain;
use creeer_terrain::cube::CubeCoord;

/// A cell: its face and its place on the face's grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cell {
    pub face: u8,
    pub i: i32,
    pub j: i32,
}

impl Cell {
    /// Its key: its face and grid place, packed (as a thing's id holds it, above its index).
    pub fn key(self) -> u64 {
        key(self)
    }

    /// The cell of key `k`.
    pub fn from_key(k: u64) -> Self {
        cell_of_id(k << INDEX_BITS)
    }
}

/// Bits for a cell's index on its face, and for a thing's in its cell.
const AXIS_BITS: u32 = 22;
pub(crate) const INDEX_BITS: u32 = 12;

/// The grid of cells on a planet.
#[derive(Clone, Debug)]
pub struct Cells {
    /// Cell side in face coordinates.
    step: f64,
    pub(crate) seed: u64,
}

impl Cells {
    /// Cells about `cell` metres a side on a planet of `radius` (m) and `seed`.
    pub fn new(cell: f64, radius: f64, seed: u64) -> Self {
        Self {
            step: cell / radius,
            seed,
        }
    }

    /// The cell direction `d` lies in.
    pub fn cell_of(&self, d: DVec3) -> Cell {
        let c = CubeCoord::from_direction(d);
        #[allow(clippy::cast_possible_truncation)] // within the face: a few hundred thousand
        let index = |s: f64| (s / self.step).floor() as i32;
        Cell {
            face: c.face,
            i: index(c.s),
            j: index(c.t),
        }
    }

    /// The cells within `radius` (m) of point `p`: every cell some point of the disc about `p`
    /// lies in. The disc is sampled at a third of the smallest cell (the warp makes a cell
    /// 1/1.35 of `cell` across at the least, between a face's middle and its edge), so none is
    /// missed (G1.6c: sampled at a cell's size, cells were skipped, and stones came and went as
    /// the camera moved).
    pub fn cells_near(&self, p: DVec3, radius: f64) -> Vec<Cell> {
        let up = p.normalize();
        let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let spacing = self.step * p.length() / 1.35 / 3.0;
        #[allow(clippy::cast_possible_truncation)] // a few dozen
        let n = (radius / spacing).ceil() as i32;
        let mut out = std::collections::BTreeSet::new();
        for a in -n..=n {
            for b in -n..=n {
                let off = (east * f64::from(a) + north * f64::from(b)) * spacing;
                if off.length() <= radius + spacing {
                    out.insert(self.cell_of(p + off));
                }
            }
        }
        out.into_iter().collect()
    }

    /// The cells about `p` within `radius` (m), sampled lightly: its own and those at eight
    /// points round it at the radius and half of it (for a radius under a cell, each cell a disc
    /// that size touches but at the slimmest corners).
    pub fn cells_about(&self, p: DVec3, radius: f64) -> Vec<Cell> {
        let up = p.normalize();
        let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
        let mut out = vec![self.cell_of(p)];
        for k in 0..8 {
            let (s, c) = creeer_math::det::sin_cos(f64::from(k) * std::f64::consts::FRAC_PI_4);
            for r in [0.5 * radius, radius] {
                out.push(self.cell_of(p + (east * c + north * s) * r));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The generator for what `cell` holds, apart for each `salt` (0: the loose things').
    pub(crate) fn rng(&self, cell: Cell, salt: u64) -> Rng {
        Rng::new(self.seed ^ salt ^ key(cell).wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    /// `cell`'s middle, if it lies on its face.
    pub(crate) fn mid(&self, cell: Cell) -> Option<CubeCoord> {
        let mid = CubeCoord {
            face: cell.face,
            s: (f64::from(cell.i) + 0.5) * self.step,
            t: (f64::from(cell.j) + 0.5) * self.step,
        };
        (mid.s.abs() <= 1.0 && mid.t.abs() <= 1.0).then_some(mid)
    }

    /// `cell`'s area (m²) on a sphere of `radius`.
    pub(crate) fn area(&self, cell: Cell, radius: f64) -> f64 {
        let corner = |i: i32, j: i32| {
            CubeCoord {
                face: cell.face,
                s: f64::from(i) * self.step,
                t: f64::from(j) * self.step,
            }
            .direction()
        };
        let (a, b, c) = (
            corner(cell.i, cell.j),
            corner(cell.i + 1, cell.j),
            corner(cell.i, cell.j + 1),
        );
        (b - a).cross(c - a).length() * radius * radius
    }

    /// A random point of `cell` on the ground.
    pub(crate) fn place(&self, terrain: &Terrain, cell: Cell, rng: &mut Rng) -> DVec3 {
        on_ground(terrain, self.draw(cell, rng))
    }

    /// A random direction in `cell` (the draws `place` makes, without finding the ground).
    pub(crate) fn draw(&self, cell: Cell, rng: &mut Rng) -> DVec3 {
        let s = (f64::from(cell.i) + rng.unit()) * self.step;
        let t = (f64::from(cell.j) + rng.unit()) * self.step;
        CubeCoord {
            face: cell.face,
            s,
            t,
        }
        .direction()
    }
}

/// A cell's key: its face and grid place, packed.
pub(crate) fn key(cell: Cell) -> u64 {
    let offset = |x: i32| (i64::from(x) + (1 << (AXIS_BITS - 1))) as u64 & ((1 << AXIS_BITS) - 1);
    (u64::from(cell.face) << (2 * AXIS_BITS)) | (offset(cell.i) << AXIS_BITS) | offset(cell.j)
}

/// The cell a thing's id (`key << INDEX_BITS | index`, below `high` flag bits) is in.
pub(crate) fn cell_of_id(id: u64) -> Cell {
    let k = (id & ((1u64 << (2 * AXIS_BITS + 3 + INDEX_BITS)) - 1)) >> INDEX_BITS;
    let mask = (1u64 << AXIS_BITS) - 1;
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)] // as packed
    Cell {
        face: (k >> (2 * AXIS_BITS)) as u8,
        i: ((k >> AXIS_BITS) & mask) as i32 - (1 << (AXIS_BITS - 1)),
        j: (k & mask) as i32 - (1 << (AXIS_BITS - 1)),
    }
}

/// Density tolerance (m): a point whose density is within this of zero is on the surface.
const SURFACE_TOL: f64 = 1e-4;

/// The ground along direction `d`: from the heights, then onto the terrain's density
/// (edits included), Newton steps along the ray until on the surface. The usual three
/// steps are kept exactly (converged placements feed deterministic generation — forest
/// and scatter positions are bit-identical on every machine, LAWS 10 — and three already
/// land on unedited ground, the density there being linear along the ray); only when
/// still off the surface after them — down a dug shaft, whose density is the constant
/// brush radius so each step advances only that far and three stopped floating
/// mid-shaft — iterate on to convergence, bounded like `ground_under`'s walk.
/// Past the 30-step cap (shafts deeper than 30 brush radii), a bracketed march
/// ([`bracketed_surface`]) continues from the capped point; a draw the capped march
/// converged on returns before it is consulted, bit-identical to the capped march alone.
pub(crate) fn on_ground(terrain: &Terrain, d: DVec3) -> DVec3 {
    let mut p = d * (terrain.planet().radius + terrain.surface_height(d));
    for _ in 0..3 {
        p -= d * terrain.density(p);
    }
    for _ in 3..30 {
        let density = terrain.density(p);
        if density.abs() < SURFACE_TOL {
            return p;
        }
        p -= d * density;
    }
    let density = terrain.density(p);
    if density.abs() < SURFACE_TOL || !density.is_finite() {
        return p;
    }
    // The longest search that can still meet the generated surface on this line: from
    // the capped point to the centre, then out to the far side's largest possible
    // radius (the datum's equator plus the tallest height the model can make).
    let planet = terrain.planet();
    let largest_radius = planet.datum.equatorial_radius() + planet.elevation.max_height();
    let max_travel = p.dot(d).abs() + largest_radius;
    bracketed_surface(|q| terrain.density(q), d, p, density, max_travel).unwrap_or(p)
}

/// Continues a march that stopped off the surface at `start` (density there
/// `start_density`, still in air when positive or in rock when negative) to a
/// surface crossing on the line through `start` along `d`, in the spirit of the
/// physics crate's `ground_ray`: the sign change is bracketed by doubling steps from
/// the density at `start` (the distance the Newton march was advancing per step, e.g.
/// a dug shaft's brush radius), then bisected inside the bracket to
/// [`SURFACE_TOL`]. The coordinate `s` is metres travelled inward from `start` (the
/// point is `start - d * s`); density falls with `s` across a surface, from positive
/// in air to negative in rock. `None` when no sign change is sampled within
/// `max_travel` (m) of `start`, or a reading is not finite: the caller then keeps its
/// own point. Density readings: at most one per doubling — at most
/// `ceil(log2(max_travel / |start_density|)) + 1` — plus at most one per bisection,
/// `ceil(log2(bracket / SURFACE_TOL))` of them (the bracket is at most the last
/// doubling step, so at most `max_travel`), plus the closing midpoint reading.
pub(crate) fn bracketed_surface(
    density_at: impl Fn(DVec3) -> f64,
    d: DVec3,
    start: DVec3,
    start_density: f64,
    max_travel: f64,
) -> Option<DVec3> {
    if !start_density.is_finite()
        || start_density == 0.0
        || !max_travel.is_finite()
        || max_travel <= 0.0
    {
        return None;
    }
    // In air the surface is inward; in rock it is back outward.
    let inward = start_density > 0.0;
    let sign = if inward { 1.0 } else { -1.0 };
    let mut step = start_density.abs();
    let mut travelled = 0.0;
    let mut prev_s = 0.0;
    let (mut lo, mut hi) = loop {
        if travelled >= max_travel {
            return None;
        }
        let increment = step.min(max_travel - travelled);
        travelled += increment;
        let s = sign * travelled;
        let q = start - d * s;
        let value = density_at(q);
        if !value.is_finite() {
            return None;
        }
        if value.abs() < SURFACE_TOL {
            return Some(q);
        }
        if (inward && value <= 0.0) || (!inward && value >= 0.0) {
            break if inward { (prev_s, s) } else { (s, prev_s) };
        }
        prev_s = s;
        step *= 2.0;
    };
    // Bisection: `lo` reads in air (positive), `hi` in rock (negative). Halving the
    // bracket once per reading reaches SURFACE_TOL width in the readings counted here.
    let mut width = hi - lo;
    let mut bisections = 0usize;
    while width > SURFACE_TOL {
        width *= 0.5;
        bisections += 1;
    }
    for _ in 0..bisections {
        let mid_s = lo + 0.5 * (hi - lo);
        if mid_s <= lo || mid_s >= hi {
            break;
        }
        let q = start - d * mid_s;
        let value = density_at(q);
        if !value.is_finite() {
            return None;
        }
        if value.abs() < SURFACE_TOL {
            return Some(q);
        }
        if value > 0.0 {
            lo = mid_s;
        } else {
            hi = mid_s;
        }
    }
    let q = start - d * (lo + 0.5 * (hi - lo));
    density_at(q).is_finite().then_some(q)
}
