//! An open vessel's mesh (ADR-0169; `art-style.md` §6a: what is modelled by hand or cast is round
//! at every edge): the simulated box with its hollow, its corners, foot and lip rounded, in its
//! token's surface. Made at its own size, for a wall is as thick on a large one as on a small.

use crate::mesh::{MeshData, MeshVertex};
use crate::vertex::Grain;
use creeer_math::glam::{Vec2, Vec3};

/// Points round a quarter of a corner, and round a quarter of an edge.
const CORNER: usize = 6;
const EDGE: usize = 4;
/// A corner's radius as a share of its narrower side's half; at most (m).
const ROUND: f32 = 0.42;
const ROUND_MOST: f32 = 0.03;

/// One ring of the profile: how far in from the outer side, how high, and which way it faces
/// (out, up).
struct Ring {
    inset: f32,
    high: f32,
    out: f32,
    up: f32,
}

/// The profile from the middle of the foot, up the outside, over the lip and down into the hollow.
fn profile(half: Vec3, wall: f32) -> Vec<Ring> {
    let mut rings = Vec::new();
    let quarter = |k: usize| {
        #[allow(clippy::cast_precision_loss)] // a few
        let a = std::f32::consts::FRAC_PI_2 * k as f32 / EDGE as f32;
        (a.sin(), a.cos())
    };
    let foot = (0.6 * wall).min(0.3 * half.y);
    for k in 0..=EDGE {
        let (s, c) = quarter(k);
        rings.push(Ring {
            inset: foot * (1.0 - s),
            high: -half.y + foot * (1.0 - c),
            out: s,
            up: -c,
        });
    }
    let lip = 0.5 * wall;
    for k in 0..=2 * EDGE {
        #[allow(clippy::cast_precision_loss)]
        let (s, c) = (std::f32::consts::FRAC_PI_2 * k as f32 / EDGE as f32).sin_cos();
        rings.push(Ring {
            inset: lip * (1.0 - c),
            high: half.y - lip * (1.0 - s),
            out: c,
            up: s,
        });
    }
    let inner = (0.8 * wall).min(0.3 * (half.y - 0.5 * wall));
    for k in 0..=EDGE {
        let (s, c) = quarter(k);
        rings.push(Ring {
            inset: wall + inner * (1.0 - c),
            high: -half.y + wall + inner * (1.0 - s),
            out: -c,
            up: s,
        });
    }
    rings
}

/// A vessel of `half` extents (m) with walls and a floor `wall` thick (m), of `token`.
pub fn vessel(half: Vec3, wall: f32, token: u16) -> MeshData {
    let around = 4 * (CORNER + 1);
    let radius = (ROUND * half.x.min(half.z))
        .min(ROUND_MOST)
        .max(1.05 * wall);
    let radius = radius.min(0.95 * half.x.min(half.z));
    let mut mesh = MeshData::default();
    let vertex =
        |p: Vec3, n: Vec3| MeshVertex::plain(p.into(), n.into()).as_part(token, Grain::Solid, None);
    let rings = profile(half, wall);
    for ring in &rings {
        for quarter in 0..4 {
            for k in 0..=CORNER {
                #[allow(clippy::cast_precision_loss)]
                let turn =
                    std::f32::consts::FRAC_PI_2 * (quarter as f32 + k as f32 / CORNER as f32);
                let way = Vec2::new(turn.cos(), turn.sin());
                let to = std::f32::consts::FRAC_PI_4
                    + std::f32::consts::FRAC_PI_2 * {
                        #[allow(clippy::cast_precision_loss)]
                        let q = quarter as f32;
                        q
                    };
                let sign = Vec2::new(to.cos(), to.sin()).signum();
                let r = radius.max(ring.inset);
                let middle = sign * (Vec2::new(half.x, half.z) - Vec2::splat(r));
                let at = middle + way * (r - ring.inset);
                mesh.vertices.push(vertex(
                    Vec3::new(at.x, ring.high, at.y),
                    Vec3::new(way.x * ring.out, ring.up, way.y * ring.out),
                ));
            }
        }
    }
    let index =
        |ring: usize, k: usize| u32::try_from(ring * around + k % around).expect("a small mesh");
    for ring in 0..rings.len() - 1 {
        for k in 0..around {
            let (a, b) = (index(ring, k), index(ring, k + 1));
            let (c, d) = (index(ring + 1, k), index(ring + 1, k + 1));
            mesh.indices.extend([a, c, b, b, c, d]);
        }
    }
    // The foot and the hollow's floor, closed as fans.
    for (ring, high, up) in [(0, -half.y, -1.0), (rings.len() - 1, wall - half.y, 1.0)] {
        let middle = u32::try_from(mesh.vertices.len()).expect("a small mesh");
        let n = Vec3::new(0.0, up, 0.0);
        mesh.vertices.push(vertex(Vec3::new(0.0, high, 0.0), n));
        for k in 0..around {
            let (a, b) = (index(ring, k), index(ring, k + 1));
            let [a, b] = if up > 0.0 { [b, a] } else { [a, b] };
            mesh.indices.extend([middle, a, b]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It fills its box, faces outward, and holds what the simulated one holds, but for its
    /// rounded edges.
    #[test]
    fn a_vessel_is_its_box_with_its_hollow() {
        for (half, wall) in [
            (Vec3::new(0.045, 0.045, 0.045), 0.008),
            (Vec3::new(0.08, 0.025, 0.03), 0.008),
            (Vec3::new(0.07, 0.03, 0.055), 0.01),
        ] {
            let mesh = vessel(half, wall, 3);
            let p = |k: u32| Vec3::from(mesh.vertices[k as usize].position);
            let most =
                (mesh.vertices.iter()).fold(Vec3::ZERO, |m, v| m.max(Vec3::from(v.position).abs()));
            assert!((most - half).abs().max_element() < 1e-5, "{most}");
            // Its walls' volume, by the divergence theorem: positive if it faces outward.
            let mut volume = 0.0;
            for t in mesh.indices.chunks(3) {
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                volume += a.dot(b.cross(c)) / 6.0;
                let n = (b - a).cross(c - a);
                let given = Vec3::from(mesh.vertices[t[0] as usize].normal);
                assert!(n.length() < 1e-10 || n.dot(given) > -1e-9, "inside out");
            }
            let inner = half - Vec3::new(wall, 0.5 * wall, wall);
            let whole = 8.0 * (half.element_product() - inner.element_product());
            assert!(
                (0.7..1.02).contains(&(volume / whole)),
                "{volume} of {whole}"
            );
        }
    }
}
