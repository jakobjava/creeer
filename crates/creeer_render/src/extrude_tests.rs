//! Unit tests for 2D→3D extruded and revolved mechanical solid meshes (`extrude.rs`).

use super::*;
use std::f32::consts::PI;

fn signed_volume(mesh: &MeshData) -> f32 {
    let mut vol = 0.0_f32;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| Vec3::from(mesh.vertices[i as usize].position));
        vol += a.dot(b.cross(c)) / 6.0;
    }
    vol
}

fn assert_outward_normals(mesh: &MeshData) {
    assert!(!mesh.indices.is_empty());
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| Vec3::from(mesh.vertices[i as usize].position));
        let face = (b - a).cross(c - a);
        if face.length_squared() < 1e-12 {
            continue;
        }
        for &idx in tri {
            let n = Vec3::from(mesh.vertices[idx as usize].normal);
            assert!((n.length() - 1.0).abs() < 1e-4, "non-unit normal {n}");
            assert!(
                face.dot(n) > 0.0,
                "triangle winding disagrees with vertex normal"
            );
        }
    }
    assert!(
        signed_volume(mesh) > 0.0,
        "mesh must enclose positive volume: {}",
        signed_volume(mesh)
    );
}

#[test]
fn extruded_spur_gear_is_watertight_and_outward() {
    for teeth in [8_u16, 12, 16, 24, 32] {
        let r = f32::from(teeth) * 0.01;
        let contour = spur_gear_contour(r, teeth);
        let mesh = extrude_polygon(&contour, r * 0.25, 0.024);
        assert_outward_normals(&mesh);
        let expected_annulus = PI * (r * r - (r * 0.25).powi(2)) * 0.048;
        let vol = signed_volume(&mesh);
        assert!(
            (vol - expected_annulus).abs() < expected_annulus * 0.35,
            "{teeth}T volume {vol} vs expected ~{expected_annulus}"
        );
    }
}

#[test]
fn saw_cam_and_pulley_meshes_face_outwards() {
    let saw = extrude_polygon(&saw_blade_contour(0.28, 28), 0.04, 0.004);
    assert_outward_normals(&saw);
    let cam = extrude_polygon(&cam_lobe_contour(0.08, 0.09, 32), 0.045, 0.03);
    assert_outward_normals(&cam);
    let pulley = grooved_pulley(0.20, 0.065, 0.045, 24);
    assert_outward_normals(&pulley);
}
