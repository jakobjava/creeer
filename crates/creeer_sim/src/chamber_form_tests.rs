//! Measured formation (sim, G3.2 live hook): boards, bores and bags
//! measured off matter, refusals on matter that does not carry them.
//! Bands are the parts' own dimensions (the step-5 reference board
//! 0.75 x 0.35 x 0.025 m), asserted exactly, never fitted.

use crate::chamber::ChamberGeom;
use crate::chamber::form::{bore_diameter_m, measure_bag, measure_board, measure_bore_area_m2};
use crate::hearth::Port;
use crate::items::Form;
use crate::solid::{FaceSurface, SolidBody, shapes};
use creeer_math::glam::DVec3;

fn board(half: DVec3) -> SolidBody {
    let cell = shapes::cell_box(DVec3::ZERO, half, FaceSurface::CutWood).expect("box cell");
    SolidBody::from_cells(vec![cell], "spruce_c24", 420.0, None)
}

#[test]
fn a_board_solid_measures_its_outline_spans_and_axes() {
    // The step-5 reference board: 0.75 long, 0.35 wide, 25 mm thick,
    // length along local x, thickness along y.
    let m = measure_board(&board(DVec3::new(0.375, 0.0125, 0.175))).expect("a board slab");
    assert!(
        (m.board_length_m - 0.75).abs() < 1e-12,
        "span {}",
        m.board_length_m
    );
    assert!(
        (m.thickness_m - 0.025).abs() < 1e-12,
        "thick {}",
        m.thickness_m
    );
    assert_eq!((m.along_axis, m.width_axis, m.thickness_axis), (0, 2, 1));
    assert_eq!(m.stations.len(), 5);
    for (i, s) in m.stations.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let expect_along = 0.75 * i as f64 / 4.0;
        assert!(
            (s.along_m - expect_along).abs() < 1e-12,
            "station {i} along"
        );
        assert!(
            (s.width_m - 0.35).abs() < 1e-9,
            "station {i} width {} (a slab is full width to its ends)",
            s.width_m
        );
    }
}

#[test]
fn non_board_matter_refuses_to_measure() {
    // A cube is not a slab (thickness = width).
    assert!(measure_board(&board(DVec3::new(0.1, 0.1, 0.1))).is_none());
    // A stick is not a board (width under the floor).
    assert!(measure_board(&board(DVec3::new(0.4, 0.025, 0.025))).is_none());
    // A scrap is not a chamber board (span under the floor).
    assert!(measure_board(&board(DVec3::new(0.05, 0.006, 0.04))).is_none());
}

#[test]
fn a_hollow_piece_measures_its_bore_and_a_solid_piece_refuses() {
    // A tube piece: 90 mm long, 45 mm square outside, 5 mm wall:
    // bore 35 x 35 mm = 0.001225 m2.
    let tube = Form::Block {
        size: DVec3::new(0.09, 0.045, 0.045),
    };
    let area = measure_bore_area_m2(&tube, 0.005).expect("a bore");
    assert!((area - 0.035 * 0.035).abs() < 1e-12, "bore {area}");
    // The same piece solid (no wall) has no bore: refusal, not a default.
    assert!(measure_bore_area_m2(&tube, 0.0).is_none());
    // A wall that eats the inside refuses too.
    assert!(measure_bore_area_m2(&tube, 0.023).is_none());
    // A rod is not a hollow piece in this model.
    assert!(
        measure_bore_area_m2(
            &Form::Rod {
                radius: 0.02,
                length: 0.1
            },
            0.005
        )
        .is_none()
    );
    // Diameter form of the same section (for rig comparisons).
    assert!((bore_diameter_m(area) - 0.0395).abs() < 1e-3);
}

#[test]
fn a_bag_measures_mouth_and_skin_dead_volume() {
    // A flattened bag: 0.65 along, 18 mm thick, 0.30 wide, 3 mm skin.
    let bag = Form::Block {
        size: DVec3::new(0.65, 0.018, 0.30),
    };
    let m = measure_bag(&bag, 0.003).expect("a bag");
    let inside = 0.644 * 0.012 * 0.294;
    let outer = 0.65 * 0.018 * 0.30;
    assert!(
        (m.dead_volume_m3 - (outer - inside)).abs() < 1e-15,
        "dead {}",
        m.dead_volume_m3
    );
    assert!(
        (m.mouth_area_m2 - 0.012 * 0.294).abs() < 1e-15,
        "mouth {}",
        m.mouth_area_m2
    );
    // Solid leather sheet (no hollow) is not a bag by this measure.
    assert!(measure_bag(&bag, 0.0).is_none());
}

#[test]
fn measured_parts_build_the_reference_wedge_volume() {
    // Board + nozzle + bag measured above compose the step-5 wedge:
    // rectangular outline, so V(h_tip) = dead + W*L*h/2 exactly.
    let m = measure_board(&board(DVec3::new(0.375, 0.0125, 0.175))).expect("board");
    let nozzle_area = measure_bore_area_m2(
        &Form::Block {
            size: DVec3::new(0.09, 0.045, 0.045),
        },
        0.005,
    )
    .expect("bore");
    let bag = measure_bag(
        &Form::Block {
            size: DVec3::new(0.65, 0.018, 0.30),
        },
        0.003,
    )
    .expect("bag");
    let port = |area: f64| Port {
        area_m2: area,
        discharge_coeff: 0.62,
    };
    let geom = ChamberGeom::wedge(
        m.stations,
        m.board_length_m,
        0.9 * m.board_length_m,
        bag.dead_volume_m3,
        port(nozzle_area),
        port(bag.mouth_area_m2),
        1.25e-7,
        293.15,
    );
    let h_tip = 0.20;
    let expect = bag.dead_volume_m3 + 0.5 * 0.35 * 0.75 * h_tip;
    let got = geom.volume_m3(h_tip);
    assert!(
        (got - expect).abs() / expect < 1e-9,
        "wedge volume at 20 cm tip gap: got {got:.6} m3, parts say {expect:.6} m3"
    );
    // Drive: dV/dh is the parts' moment over the span.
    let coeff_expect = 0.5 * 0.35 * 0.75;
    assert!(
        (geom.volume_per_drive_m2() - coeff_expect).abs() < 1e-12,
        "volume coefficient {} vs {coeff_expect}",
        geom.volume_per_drive_m2()
    );
}
