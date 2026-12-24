//! Shavings: as long as they came off, on the edge while they do, seen from everywhere.

use super::shape::SHORTER;
use super::*;
use creeer_render::MeshVertex;

const SIZE: Size = Size {
    long: 0.12,
    wide: 0.02,
    thick: 4e-4,
};

#[test]
fn a_shaving_is_as_long_as_what_came_off() {
    let mesh = curl(SIZE, None);
    let at = |v: &MeshVertex| DVec3::from_array(v.position.map(f64::from));
    // Its outer skin, the first of every four faces.
    let outer: f64 = (mesh.indices.chunks(24))
        .flat_map(|step| step[..6].chunks(3))
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| at(&mesh.vertices[i as usize]));
            0.5 * (b - a).cross(c - a).length()
        })
        .sum();
    let long = outer / SIZE.wide;
    assert!(
        (0.85..1.05).contains(&(long / (SIZE.long * SHORTER))),
        "{long}"
    );
    // And no wider round than so much wood wound up: a thicker one is wound wider.
    let (_, r) = wound(SIZE);
    assert!((3e-3..12e-3).contains(&r), "{r}");
    assert!(
        wound(Size {
            thick: 1e-3,
            ..SIZE
        })
        .1 > r
    );
    for v in &mesh.vertices {
        let p = at(v);
        assert!(DVec3::new(p.x, 0.0, p.z).length() <= r + 1e-6 && p.is_finite());
    }
}

/// Whichever way the edge goes and its length runs, the newest of the shaving is on the edge and
/// the rest over the wood, ahead of the blade.
#[test]
fn it_stands_on_the_edge_over_the_wood() {
    for (along, way) in [
        (DVec3::Z, DVec3::X),
        (-DVec3::Z, DVec3::X),
        (DVec3::Z, -DVec3::X),
        (DVec3::X, DVec3::Z),
    ] {
        let g = Growing {
            size: SIZE,
            material: Material::dielectric([1.0; 3], 1.0),
            token: None,
            at: DVec3::ZERO,
            along,
            out: DVec3::Y,
            way,
            idle: 0.0,
            brittle: false,
            mesh: None,
            drawn: 0.0,
        };
        let f = g.frame();
        let mesh = curl(SIZE, None);
        let at =
            |v: &MeshVertex| f.position + f.rotation * DVec3::from_array(v.position.map(f64::from));
        let off = |v: &MeshVertex| at(v).reject_from(along).length();
        let nearest = mesh.vertices.iter().map(off).fold(f64::MAX, f64::min);
        assert!(nearest < 1e-5, "{nearest}");
        assert!(f.position.dot(way) > 0.0 && f.position.y > 0.0);
        let low = (mesh.vertices.iter())
            .map(|v| at(v).y)
            .fold(f64::MAX, f64::min);
        assert!(low > -2.5e-3, "{low}");
    }
}
