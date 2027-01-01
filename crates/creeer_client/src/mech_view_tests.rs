use super::*;
use crate::solid_meshes::{plain_paints, solid_to_meshes};
use creeer_sim::solid::{ConvexCell, ConvexFace, FaceSurface, SolidBody};

fn gear_view(measured_solid: Option<EntityId>) -> MechPartView {
    MechPartView {
        id: 9,
        spec: MechSpec::Gear {
            radius: 0.12,
            teeth: 12,
        },
        axle: Some(1),
        measured_solid,
        pos: DVec3::ZERO,
        axis: DVec3::Z,
        angle: 0.0,
        speed: 0.0,
        torque: 0.0,
        brake: false,
        rope_out: 0.0,
        hooked: None,
        tension: 0.0,
        cam_lift: 0.0,
    }
}

#[test]
fn measured_gear_with_cells_present_is_not_drawn_analytically() {
    let held: std::collections::BTreeSet<u32> = [77].into_iter().collect();
    assert!(crate::mech_meshes::gear_drawn_from_cells(
        &gear_view(Some(EntityId(77))),
        &held
    ));
    // Kit gear (no solid behind it): analytic contour, as before.
    assert!(!crate::mech_meshes::gear_drawn_from_cells(
        &gear_view(None),
        &held
    ));
    // Measured, but this client has no cells yet: analytic fallback at
    // the measured numbers until the solid arrives.
    assert!(!crate::mech_meshes::gear_drawn_from_cells(
        &gear_view(Some(EntityId(78))),
        &held
    ));
}

/// One convex prism cell: a CCW polygon extruded along Z (test staging
/// mirroring the sim's measured-gear fixtures).
fn prism_cell(points: &[(f64, f64)], z0: f64, z1: f64) -> ConvexCell {
    let n = points.len();
    let mut vertices: Vec<DVec3> = points.iter().map(|&(x, y)| DVec3::new(x, y, z0)).collect();
    vertices.extend(points.iter().map(|&(x, y)| DVec3::new(x, y, z1)));
    let face = |normal: DVec3, ring: Vec<usize>| ConvexFace {
        normal,
        offset: normal.dot(vertices[ring[0]]),
        ring,
        surface: FaceSurface::CutWood,
    };
    let mut faces = vec![
        face(DVec3::NEG_Z, (0..n).rev().collect()),
        face(DVec3::Z, (n..2 * n).collect()),
    ];
    for k in 0..n {
        let next = (k + 1) % n;
        let e1 = vertices[next] - vertices[k];
        let e2 = vertices[n + next] - vertices[k];
        faces.push(face(
            e1.cross(e2).normalize_or_zero(),
            vec![k, next, n + next, n + k],
        ));
    }
    ConvexCell::from_mesh(vertices, faces).expect("authored prism cell")
}

/// LAWS 4 for a measured gear: the mesh `solid_meshes` builds from the
/// gear's cells has the gear's outline — a missing tooth is missing in
/// the drawing (the analytic contour would put a tip there), and a
/// present tooth reaches its tip — both within a millimetre-scale band.
#[test]
fn measured_gear_rendered_outline_matches_its_cells() {
    let (bore, root, tip, teeth) = (0.031, 0.103, 0.137, 12usize);
    let pitch_a = TAU / teeth as f64;
    let mut cells = Vec::new();
    let pol = |r: f64, a: f64| (r * det::cos(a), r * det::sin(a));
    for i in 0..teeth {
        let a0 = pitch_a * i as f64;
        let a1 = pitch_a * (i as f64 + 1.0);
        cells.push(prism_cell(
            &[pol(bore, a0), pol(root, a0), pol(root, a1), pol(bore, a1)],
            -0.025,
            0.025,
        ));
    }
    for i in 0..teeth {
        if i == 0 {
            continue; // the missing tooth
        }
        let c = pitch_a * i as f64 + 0.5 * pitch_a;
        cells.push(prism_cell(
            &[
                pol(root, c - 0.22 * pitch_a),
                pol(tip, c - 0.13 * pitch_a),
                pol(tip, c + 0.13 * pitch_a),
                pol(root, c + 0.22 * pitch_a),
            ],
            -0.025,
            0.025,
        ));
    }
    let solid = SolidBody::from_cells(cells, "test_timber", 800.0, Some(DVec3::Z));
    let (bark_material, inner) = plain_paints(None, true);
    let paint = crate::solid_meshes::SolidPaint {
        face: None,
        bark_token: None,
        marks_token: None,
        bark_tone: 0.5,
        open_ends: false,
        height: crate::solid_meshes::HeightMode::Flat,
        cut_token: None,
        ring_width_m: 0.0018,
        sapwood_m: 0.09,
        bark_m: 0.008,
        bark_material,
        bark_heat: None,
        cut_material: inner,
        cut_heat: None,
        natural_material: inner,
        natural_heat: None,
    };
    let (bark, cut, natural, _turn) = solid_to_meshes(&solid, &paint);
    // Plain paint (no bark/cut tokens) keeps the solid frame: the bore
    // axis is +Z and radii live in XY at the mesh vertices themselves.
    let sector_max = |theta: f64| -> f64 {
        let mut best = 0.0f64;
        for mesh in [&bark, &cut, &natural] {
            for v in &mesh.vertices {
                let (x, y) = (f64::from(v.position[0]), f64::from(v.position[1]));
                let mut d = (det::atan2(y, x) - theta).abs();
                if d > std::f64::consts::PI {
                    d = TAU - d;
                }
                if d < 0.09 {
                    best = best.max((x * x + y * y).sqrt());
                }
            }
        }
        best
    };
    let missing = sector_max(0.5 * pitch_a);
    let present = sector_max(1.5 * pitch_a);
    assert!(
        present >= tip - 0.001,
        "drawn present tooth reaches its tip: {present:.4} vs {tip}"
    );
    assert!(
        missing <= root + 0.0015,
        "drawn missing tooth stays at the root: {missing:.4} vs {root}"
    );
    assert!(
        present - missing > 0.02,
        "the drawing tells the missing tooth from a present one"
    );
}

#[test]
fn rotation_helpers_are_always_right_handed() {
    for axis in [
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        DVec3::new(1.0, 2.0, -3.0).normalize(),
    ] {
        for step in 0..8 {
            let a = TAU * f64::from(step) / 8.0;
            let (u, v, w) = spin_frame(axis, a);
            assert!((DMat3::from_cols(u, v, w).determinant() - 1.0).abs() < 1e-9);
            let q_spar = frame_rot(u, v);
            assert!((DMat3::from_quat(q_spar).determinant() - 1.0).abs() < 1e-9);
            assert!((q_spar * DVec3::X - u).length() < 1e-9);
            assert!((q_spar * DVec3::Y - v).length() < 1e-9);
            let q_cyl = cyl_rot(u, w);
            assert!((q_cyl * DVec3::Y - w).length() < 1e-9);
            assert!((q_cyl * DVec3::X - u).length() < 1e-9);
        }
    }
}
