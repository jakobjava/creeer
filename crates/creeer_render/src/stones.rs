//! Broken stones (ADR-0169): a unit sphere's levels cut by a few planes with their arrises worn
//! round, and a little uneven, so that a lump of rock, ore or charcoal has faces and corners and
//! is no egg. Each fills the unit box, and stays within the ellipsoid it is simulated as to a
//! tenth of its size.

use crate::mesh::{MeshData, MeshVertex};
use crate::primitives::{LEVELS, sphere_levels};
use creeer_math::glam::Vec3;

/// So many stones, no two alike.
pub const STONES: usize = 6;
/// So many planes cut each.
const FACES: usize = 13;
/// How sharp the arrises are: the exponent of the smooth least of the planes' distances.
const SHARP: f32 = 14.0;

/// A number in 0..1 for `n` of stone `k`.
fn chance(k: usize, n: usize) -> f32 {
    let mut h = (k as u64 + 1)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add((n as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9));
    h = (h ^ (h >> 31)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 29;
    #[allow(clippy::cast_precision_loss)] // 24 bits
    let f = (h & 0xff_ffff) as f32 / 16_777_216.0;
    f
}

/// The planes stone `k` is cut by: their normals, spread over the sphere (a spiral, each pushed
/// aside by chance), and how far out they lie.
fn planes(k: usize) -> [(Vec3, f32); FACES] {
    std::array::from_fn(|n| {
        #[allow(clippy::cast_precision_loss)]
        let t = (n as f32 + 0.5) / FACES as f32;
        let aside = |m: usize| chance(k, 8 * n + m) - 0.5;
        let y = 1.0 - 2.0 * t;
        let ring = (1.0 - y * y).max(0.0).sqrt();
        #[allow(clippy::cast_precision_loss)]
        let turn = 2.399_963 * n as f32 + std::f32::consts::TAU * chance(k, 997);
        let n = Vec3::new(ring * turn.cos(), y, ring * turn.sin());
        let n = (n + 0.7 * Vec3::new(aside(0), aside(1), aside(2))).normalize();
        (n, 0.74 + 0.2 * (aside(3) + 0.5))
    })
}

/// How far out the stone's skin is along unit `d`.
fn skin(planes: &[(Vec3, f32); FACES], k: usize, d: Vec3) -> f32 {
    let mut sum = 1.0f32; // (the sphere it is cut from)
    for (n, far) in planes {
        let towards = d.dot(*n).max(0.0) / far;
        sum += towards.powf(SHARP);
    }
    let r = sum.powf(-1.0 / SHARP);
    // Uneven, by a hundredth or two.
    let mut rough = 0.0;
    for (m, size) in [(0usize, 5.0f32), (1, 11.0)] {
        let shift = std::f32::consts::TAU * chance(k, 900 + m);
        rough += (d.x * size + shift).sin()
            * (d.y * size * 1.13 + 2.0 * shift).sin()
            * (d.z * size * 0.91 - shift).sin()
            * 0.1
            / size
            * 2.0;
    }
    r * (1.0 + rough)
}

/// Stone `k`'s levels, the finest of at most `segments` around, each vertex as `paint` makes it.
pub fn stone(
    k: usize,
    segments: u32,
    paint: impl Fn(MeshVertex) -> MeshVertex,
) -> Vec<(MeshData, f32)> {
    let cut = planes(k);
    let at = |d: Vec3| d * skin(&cut, k, d);
    // It fills the box: its extents along the axes, from its finest level.
    let mut levels = sphere_levels();
    levels.truncate((LEVELS.iter().filter(|n| **n <= segments).count()).max(1));
    let mut half = Vec3::ZERO;
    if let Some((finest, _)) = levels.last() {
        for v in &finest.vertices {
            half = half.max(at(Vec3::from(v.position).normalize_or(Vec3::Y)).abs());
        }
    }
    let scale = Vec3::splat(0.5) / half.max(Vec3::splat(1e-3));
    for (mesh, _) in &mut levels {
        for v in &mut mesh.vertices {
            let d = Vec3::from(v.position).normalize_or(Vec3::Y);
            let side = d.any_orthonormal_vector();
            let over = d.cross(side);
            let e = 0.015;
            // (No corner further out than a tenth over the ellipsoid it is simulated as.)
            let place = |d: Vec3| {
                let p = at(d) * scale;
                p * (0.55 / p.length().max(1e-6)).min(1.0)
            };
            let p = place(d);
            let a = place((d + side * e).normalize());
            let b = place((d + over * e).normalize());
            let n = (a - p).cross(b - p).normalize_or(d);
            let n = if n.dot(d) < 0.0 { -n } else { n };
            *v = paint(MeshVertex::plain(p.into(), n.into()));
        }
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each fills its box, stays within the sphere it is simulated as (the box's ellipsoid) to a
    /// tenth, has faces (it is further in than the sphere somewhere), and faces outward.
    #[test]
    fn a_stone_fills_its_box_and_has_faces() {
        for k in 0..STONES {
            let levels = stone(k, 48, |v| v.with_pattern(4));
            let (mesh, _) = levels.last().expect("levels");
            let r = |v: &MeshVertex| 2.0 * Vec3::from(v.position).length();
            let most = mesh.vertices.iter().map(r).fold(0.0, f32::max);
            let least = mesh.vertices.iter().map(r).fold(9.0, f32::min);
            assert!((0.98..=1.12).contains(&most), "{most}");
            assert!((0.72..0.93).contains(&least), "{least}");
            assert!(
                (mesh.vertices.iter())
                    .all(|v| { Vec3::from(v.normal).dot(Vec3::from(v.position)) > 0.0 })
            );
        }
    }
}
