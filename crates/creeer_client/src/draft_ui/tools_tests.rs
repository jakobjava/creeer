use super::*;
use creeer_building::draft::SheetPlane;

#[test]
fn snap_prioritises_endpoints_and_angles() {
    let mut sheet = Sheet::new("Test", SheetPlane::Side, 0.0);
    sheet.members.push(PlannedMember {
        start: [0.0, 0.0],
        end: [2.0, 0.0],
        width: 0.15,
        thickness: 0.075,
        part_name: None,
        on_edge: true,
    });
    let (pt, kind) = snap_point(
        [1.98, 0.02],
        None,
        &sheet,
        &[],
        &[],
        SnapSettings::default(),
        0.08,
        None,
    );
    assert_eq!(kind, SnapKind::Endpoint);
    assert!(dist(pt, [2.0, 0.0]) < 1e-9);

    let (pt2, kind2) = snap_point(
        [1.0, 0.95],
        Some([0.0, 0.0]),
        &sheet,
        &[],
        &[],
        SnapSettings::default(),
        0.08,
        Some(2.0),
    );
    assert_eq!(kind2, SnapKind::Angle);
    assert!((dist(pt2, [0.0, 0.0]) - 2.0).abs() < 1e-6);
    assert!((pt2[0] - pt2[1]).abs() < 1e-6);
}

#[test]
fn snap_point_rejects_an_infinite_typed_length() {
    let sheet = Sheet::new("Test", SheetPlane::Side, 0.0);
    let settings = SnapSettings {
        grid_step: 0.0,
        endpoints: false,
        angles: false,
        cross_refs: false,
    };
    for typed in [f64::INFINITY, f64::NAN, -3.0, 1e9] {
        let (pt, _) = snap_point(
            [1.0, 0.25],
            Some([0.0, 0.0]),
            &sheet,
            &[],
            &[],
            settings,
            0.08,
            Some(typed),
        );
        assert!(
            pt.iter().all(|v| v.is_finite()),
            "typed length {typed} must stay finite, got {pt:?}"
        );
    }
}

#[test]
fn hit_member_finds_a_loaded_negative_width_member() {
    let mut sheet = Sheet::new("Test", SheetPlane::Side, 0.0);
    sheet.members.push(PlannedMember {
        start: [0.0, 0.0],
        end: [2.0, 0.0],
        width: -0.15,
        thickness: 0.05,
        part_name: None,
        on_edge: false,
    });
    assert_eq!(hit_member(&sheet, [1.0, 0.0], 0.01), Some(0));
}

#[test]
fn ring_members_builds_closed_polygon_with_requested_subdivisions() {
    let ring = ring_members([1.0, 2.0], 1.5, 0.0, 12, PRESETS[0], true);
    assert_eq!(ring.len(), 12);
    let chord = 2.0 * 1.5 * creeer_math::det::sin(PI / 12.0);
    for (i, m) in ring.iter().enumerate() {
        assert!((m.length() - chord).abs() < 1e-9);
        let next = &ring[(i + 1) % 12];
        assert!(dist(m.end, next.start) < 1e-9);
    }
}
