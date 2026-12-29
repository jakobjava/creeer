//! A flat bar twisted about its length, as an auger's bit is made of (ADR-0157): half a turn of it,
//! so that any whole number of them one behind the other is a longer one.

use crate::mesh::MeshData;
use creeer_math::glam::{Mat3, Vec3};
use std::f32::consts::PI;

/// How thick it is, of its width; and how finely half a turn is made.
pub const THICK: f32 = 0.2;
const STEPS: u16 = 20;
/// Over its width a broad side is this many strips: what is twisted is not flat.
const ACROSS: u16 = 4;

/// Half a turn of the unit bar: along x from -0.5 to 0.5, 1 wide (y at its ends) and [`THICK`].
pub fn half_turn() -> MeshData {
    let mut mesh = MeshData::default();
    let (y, z) = (Vec3::Y, Vec3::Z);
    // Each long side: from where to where across it, and the way it faces, untwisted.
    let (wide, thick) = (0.5 * y, 0.5 * THICK * z);
    for (from, to, off, strips) in [
        (thick - wide, thick + wide, z, ACROSS),
        (wide - thick, -wide - thick, -z, ACROSS),
        (wide + thick, wide - thick, y, 1),
        (-wide - thick, thick - wide, -y, 1),
    ] {
        let at = |i: u16, j: u16| {
            let along = f32::from(i) / f32::from(STEPS);
            let turn = Mat3::from_rotation_x(PI * along);
            let p = turn * from.lerp(to, f32::from(j) / f32::from(strips));
            // (The way along it leans as far as it is from the axis; square to it and to the way
            // across it is off its face.)
            let run = Vec3::X + PI * Vec3::X.cross(p);
            let normal = run.cross(turn * (to - from)).normalize();
            let normal = normal * normal.dot(turn * off).signum();
            (p + Vec3::X * (along - 0.5), normal)
        };
        let first = u32::try_from(mesh.vertices.len()).expect("a small mesh");
        for i in 0..=STEPS {
            for j in 0..=strips {
                let (p, n) = at(i, j);
                mesh.push_vertex(p, n);
            }
        }
        let row = u32::from(strips) + 1;
        for i in 0..u32::from(STEPS) {
            for j in 0..u32::from(strips) {
                let a = first + i * row + j;
                let (b, c, d) = (a + row, a + row + 1, a + 1);
                // (Each square is bent: its diagonal one way and the other by turns, or it would be
                // too thick all along.)
                mesh.indices.extend_from_slice(&if (i + j) % 2 == 0 {
                    [a, b, c, a, c, d]
                } else {
                    [a, b, d, b, c, d]
                });
            }
        }
    }
    // Its two ends.
    for (x, turned, flip) in [(-0.5, 0.0, true), (0.5, PI, false)] {
        let turn = Mat3::from_rotation_x(turned);
        let corner = |s: f32, t: f32| turn * (wide * s + thick * t) + Vec3::X * x;
        let off = Vec3::X * x * 2.0;
        let [a, b, c, d] = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ]
        .map(|p| mesh.push_vertex(p, off));
        let ring = if flip {
            [a, c, b, a, d, c]
        } else {
            [a, b, c, a, c, d]
        };
        mesh.indices.extend_from_slice(&ring);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle faces the way its corners' normals do, and it is closed: its volume by its
    /// faces is the bar's.
    #[test]
    fn it_faces_outwards_and_is_as_much_as_the_bar_it_is_made_of() {
        let mesh = half_turn();
        let at = |i: u32| Vec3::from(mesh.vertices[i as usize].position);
        let normal = |i: u32| Vec3::from(mesh.vertices[i as usize].normal);
        let mut six = 0.0;
        for t in mesh.indices.chunks(3) {
            let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
            let faces = (b - a).cross(c - a).normalize();
            let off = (normal(t[0]) + normal(t[1]) + normal(t[2])).normalize();
            assert!(faces.dot(off) > 0.9, "{a} {b} {c}: {faces} {off}");
            six += a.dot(b.cross(c));
        }
        assert!((six / 6.0 / THICK - 1.0).abs() < 0.02, "{}", six / 6.0);
    }
}
