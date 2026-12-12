use crate::draft::{Folio, Guide, PlannedMember, Sheet, SheetPlane};
use crate::radial_pattern::RadialPattern;
use creeer_math::Frame64;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
#[test]
fn sheet_planes_project_orthogonally_with_offsets() {
    let origin = Frame64::new(DVec3::new(10.0, 20.0, 30.0), DQuat::IDENTITY);
    let side = Sheet::new("Side", SheetPlane::Side, 0.45);
    let front = Sheet::new("Front", SheetPlane::Front, -1.2);
    let top = Sheet::new("Top", SheetPlane::Top, 0.175);
    assert!((side.to_world(origin, 1.5, 0.8) - DVec3::new(11.5, 20.8, 30.45)).length() < 1e-12);
    assert!((front.to_world(origin, 0.4, 1.1) - DVec3::new(8.8, 21.1, 30.4)).length() < 1e-12);
    assert!((top.to_world(origin, -0.5, 0.3) - DVec3::new(9.5, 20.175, 30.3)).length() < 1e-12);
}
#[test]
fn world_slots_are_right_handed_and_match_endpoints() {
    let folio = Folio::starter_footbridge();
    let origin = Frame64::new(
        DVec3::new(100.0, 200.0, -50.0),
        DQuat::from_rotation_y(0.73),
    );
    let slots = folio.world_slots(origin, None);
    assert_eq!(slots.len(), 6 + 6 + 11);
    for slot in &slots {
        let len = (slot.end - slot.start).length();
        assert!((len - slot.length).abs() < 1e-9);
        assert!((slot.centre - 0.5 * (slot.start + slot.end)).length() < 1e-9);
        assert!((slot.axis().dot((slot.end - slot.start) / len) - 1.0).abs() < 1e-9);
        let x = slot.turn * DVec3::X;
        let y = slot.turn * DVec3::Y;
        let z = slot.turn * DVec3::Z;
        assert!((x.cross(y).dot(z) - 1.0).abs() < 1e-9);
    }
    assert_eq!(folio.world_slots(origin, Some(0)).len(), 6);
    assert_eq!(folio.world_slots(origin, Some(2)).len(), 11);
}
#[test]
fn cross_references_detect_perpendicular_sheets() {
    let folio = Folio::starter_footbridge();
    // Deck Plan sits at height y = 0.175; the four handrail posts (two per side) pierce y = 0.175.
    let refs = folio.cross_references(2);
    assert!(
        refs.len() >= 4,
        "expected posts piercing deck plan, got {refs:?}"
    );
    assert!(
        refs.iter()
            .any(|r| (r.at[0] - (-1.1)).abs() < 1e-6 && (r.at[1] - (-0.45)).abs() < 1e-6),
        "missing left-front post cross-ref: {refs:?}"
    );
}
#[test]
fn mirror_flips_members_and_guides_about_axis() {
    let mut s = Sheet::new("Truss", SheetPlane::Side, 0.0);
    s.guides.push(Guide::Line {
        a: [0.2, 0.0],
        b: [1.0, 1.0],
    });
    s.guides.push(Guide::Circle {
        centre: [0.5, 0.5],
        radius: 0.25,
    });
    s.members.push(PlannedMember {
        start: [0.0, 0.0],
        end: [1.2, 0.8],
        width: 0.1,
        thickness: 0.05,
        part_name: None,
        on_edge: false,
    });
    s.mirror_u(0.0);
    assert!((s.members[0].start[0] - 0.0).abs() < 1e-12);
    assert!((s.members[0].end[0] - (-1.2)).abs() < 1e-12);
    assert!((s.members[0].end[1] - 0.8).abs() < 1e-12);
    match s.guides[1] {
        Guide::Circle { centre, radius } => {
            assert!((centre[0] - (-0.5)).abs() < 1e-12);
            assert!((radius - 0.25).abs() < 1e-12);
        }
        _ => panic!("expected circle"),
    }
}
#[test]
fn ron_round_trip_is_exact() {
    let folio = Folio::starter_footbridge();
    let ron = folio.to_ron().expect("serialize");
    let loaded = Folio::from_ron(&ron).expect("deserialize");
    assert_eq!(folio, loaded);
}
fn polar(r: f64, deg: f64) -> [f64; 2] {
    let (s, c) = det::sin_cos(deg.to_radians());
    [r * c, r * s]
}
#[test]
fn radial_symmetry_replicates_sector_points_around_circle() {
    let mut pat = RadialPattern::gear_guide(12);
    assert_eq!(pat.symmetry, 12);
    assert_eq!(pat.full_contour().len(), 48);
    pat.add_radial_point([-0.14, 0.02]);
    assert_eq!(pat.full_contour().len(), pat.sector_points.len() * 12);
}
#[test]
fn a_point_across_the_sector_boundary_replaces_not_duplicates() {
    // Bug-hunt drafting #15: wrap-aware dedup in the canonical sector.
    let mut pat = RadialPattern::gear_guide(12);
    pat.sector_points.clear();
    pat.add_radial_point(polar(0.14, 29.9));
    pat.add_radial_point(polar(0.15, 0.1));
    assert_eq!(pat.sector_points.len(), 1, "wrap-neighbour must replace");
    let r = det::hypot(pat.sector_points[0][0], pat.sector_points[0][1]);
    assert!((r - 0.15).abs() < 1e-9, "replaced point radius {r}");
}
#[test]
fn gear_guide_uses_named_module_geometry() {
    // m = 2R/N, addendum 1.00·m, dedendum 1.25·m, thickness π·m/2 at pitch.
    let pat = RadialPattern::gear_guide(12);
    let module = 2.0 * pat.pitch_radius / 12.0;
    assert!((pat.tip_radius() - (pat.pitch_radius + module)).abs() < 1e-12);
    assert!((pat.root_radius() - (pat.pitch_radius - 1.25 * module)).abs() < 1e-12);
    let ang = |p: [f64; 2]| det::atan2(p[1], p[0]);
    let rad = |p: [f64; 2]| det::hypot(p[0], p[1]);
    let (p0, p1, p2, p3) = (
        pat.sector_points[0],
        pat.sector_points[1],
        pat.sector_points[2],
        pat.sector_points[3],
    );
    let at_pitch = |root: [f64; 2], tip: [f64; 2]| {
        let t = (pat.pitch_radius - rad(root)) / (rad(tip) - rad(root));
        ang(root) + t * (ang(tip) - ang(root))
    };
    let arc = (at_pitch(p2, p3) - at_pitch(p0, p1)) * pat.pitch_radius;
    assert!(
        (arc - std::f64::consts::PI * module / 2.0).abs() < 1e-9,
        "arc {arc}"
    );
}
#[test]
fn changing_symmetry_recanonicalises_sector_points() {
    // Bug-hunt drafting #15: points drawn at 12×, fold set to 36×, must stay
    // canonical in the 10° sector with a simple, duplicate-free contour.
    let mut pat = RadialPattern::gear_guide(12);
    pat.set_symmetry(36);
    let step = std::f64::consts::TAU / 36.0;
    let angles: Vec<f64> = pat
        .sector_points
        .iter()
        .map(|&p| det::atan2(p[1], p[0]).rem_euclid(step))
        .collect();
    assert!(angles.iter().all(|a| *a >= 0.0 && *a < step), "{angles:?}");
    assert!(
        angles.windows(2).all(|w| w[1] - w[0] >= step * 0.04),
        "{angles:?}"
    );
    let full = pat.full_contour();
    assert_eq!(full.len(), pat.sector_points.len() * 36);
    assert!(
        full.windows(2)
            .all(|w| { det::hypot(w[1][0] - w[0][0], w[1][1] - w[0][1]) > 1e-9 })
    );
    assert!(pat.contour_is_simple());
    pat.set_symmetry(6);
    assert!(pat.contour_is_simple());
    pat.set_symmetry(1);
    assert!(pat.contour_is_simple());
}
#[test]
fn layout_guides_carry_named_circles_spokes_and_step_ticks() {
    let pat = RadialPattern::gear_guide(12);
    let guides = pat.layout_guides();
    let radii: Vec<f64> = guides
        .iter()
        .filter_map(|g| match g {
            Guide::Circle { radius, .. } => Some(*radius),
            Guide::Line { .. } => None,
        })
        .collect();
    for want in [
        pat.bore_radius,
        pat.pitch_radius,
        pat.pitch_radius - 1.25 * (2.0 * pat.pitch_radius / 12.0),
        pat.pitch_radius + 2.0 * pat.pitch_radius / 12.0,
    ] {
        assert!(
            radii.iter().any(|r| (r - want).abs() < 1e-12),
            "circle {want}"
        );
    }
    let lines: Vec<([f64; 2], [f64; 2])> = guides
        .iter()
        .filter_map(|g| match g {
            Guide::Line { a, b } => Some((*a, *b)),
            Guide::Circle { .. } => None,
        })
        .collect();
    assert_eq!(
        lines.iter().filter(|(a, _)| *a == [0.0, 0.0]).count(),
        12,
        "spokes"
    );
    let ticks = lines
        .iter()
        .filter(|(a, b)| {
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            (det::hypot(mid[0], mid[1]) - pat.pitch_radius).abs() < 1e-12
        })
        .count();
    assert_eq!(ticks, 24, "two tick arms per division");
    // A cam (fold 1) has no spokes or ticks, but keeps its bore circle.
    let cam = RadialPattern::cam_guide(0.09, 0.34);
    let cam_guides = cam.layout_guides();
    assert!(cam_guides.iter().all(|g| matches!(g, Guide::Circle { .. })));
    assert!(cam_guides.iter().any(|g| matches!(
        g, Guide::Circle { radius, .. } if (*radius - cam.bore_radius).abs() < 1e-12
    )));
}
#[test]
fn contour_simplicity_and_pattern_validation() {
    assert!(RadialPattern::gear_guide(12).contour_is_simple());
    assert!(RadialPattern::cam_guide(0.09, 0.34).contour_is_simple());
    let mut bowtie = RadialPattern::cam_guide(0.09, 0.34);
    bowtie.sector_points = vec![[0.10, 0.0], [0.10, 0.10], [0.02, 0.02], [0.02, 0.12]];
    assert!(!bowtie.contour_is_simple());
    assert!(RadialPattern::gear_guide(12).validate().is_ok());
    let mut bad = RadialPattern::gear_guide(12);
    bad.sector_points.push([f64::NAN, 0.1]);
    assert!(bad.validate().is_err());
    let mut zero = RadialPattern::gear_guide(12);
    zero.symmetry = 0;
    assert!(zero.validate().is_err());
    let mut inside = RadialPattern::gear_guide(12);
    inside.bore_radius = inside.pitch_radius + 0.01;
    assert!(inside.validate().is_err());
}
#[test]
fn proximity_eraser_removes_the_canonical_neighbour() {
    let mut pat = RadialPattern::gear_guide(12);
    let before = pat.sector_points.len();
    let p = pat.sector_points[1];
    let rot = std::f64::consts::TAU * 5.0 / 12.0;
    let (s, c) = det::sin_cos(rot);
    let elsewhere = [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
    assert!(pat.hits_point(elsewhere, 0.005));
    assert!(pat.remove_at(elsewhere, 0.005));
    assert_eq!(pat.sector_points.len(), before - 1);
    assert!(!pat.hits_point([0.01, 0.0], 0.005));
    assert!(!pat.remove_at([0.01, 0.0], 0.005));
    assert_eq!(pat.sector_points.len(), before - 1);
}
#[test]
fn contour_check_on_a_36_tooth_gear_stays_cheap() {
    // The paper redraw runs this per frame: 144 contour edges, ~10k
    // orientation pairs. 1000 checks must stay far inside a frame budget
    // (generous bound: it guards the complexity class, not the machine).
    let pat = RadialPattern::gear_guide(36);
    let start = std::time::Instant::now();
    for _ in 0..1000 {
        assert!(pat.contour_is_simple());
    }
    let elapsed = start.elapsed();
    println!("1000 contour checks (36T): {elapsed:?}");
    assert!(elapsed < std::time::Duration::from_secs(2), "{elapsed:?}");
    // Worst case the validation bound allows: 14 sector points × fold 36
    // = 504 contour edges (≤131k pairs per check).
    let mut worst = RadialPattern::gear_guide(36);
    worst.sector_points = (0..14)
        .map(|k| polar(0.15 + 0.05 * f64::from(k % 2), f64::from(k) * 0.7))
        .collect();
    assert!(worst.validate().is_ok());
    assert!(worst.contour_is_simple());
    let start = std::time::Instant::now();
    for _ in 0..200 {
        assert!(worst.contour_is_simple());
    }
    let elapsed = start.elapsed();
    println!("200 contour checks (504 edges): {elapsed:?}");
    assert!(elapsed < std::time::Duration::from_secs(2), "{elapsed:?}");
}
#[test]
fn folio_persists_outlines_and_old_ron_loads_empty() {
    let mut folio = Folio::blank("Cog");
    folio.sheets[0].outlines.push(RadialPattern::gear_guide(12));
    let ron = folio.to_ron().expect("serialize");
    let loaded = Folio::from_ron(&ron).expect("deserialize");
    assert_eq!(loaded.sheets[0].outlines.len(), 1);
    assert_eq!(loaded.sheets[0].outlines[0].symmetry, 12);
    assert_eq!(loaded, folio);
    // Pre-outlines RON (the old Sheet shape, no `outlines` field) loads empty.
    let old = "(name: \"Old\", sheets: [(name: \"S\", plane: Side, offset: 0.0, \
               guides: [], members: [])])";
    let loaded = Folio::from_ron(old).expect("old RON loads");
    assert!(loaded.sheets[0].outlines.is_empty());
}
#[test]
fn contour_simplicity_catches_touches_duplicates_and_overlaps() {
    // REVIEW.md round 1 item 4: each polygon below passed the old
    // proper-crossing-only test as "simple" and drew in ink.
    let mk = |pts: Vec<[f64; 2]>| {
        let mut p = RadialPattern::cam_guide(0.09, 0.34);
        p.sector_points = pts;
        p
    };
    // Vertex (0.1, 0) lies on the non-incident bottom edge.
    let on_edge = mk(vec![
        [0.0, 0.0],
        [0.2, 0.0],
        [0.2, 0.2],
        [0.1, 0.2],
        [0.1, 0.0],
    ]);
    assert!(!on_edge.contour_is_simple(), "vertex-on-edge");
    // (0.1, 0.1) appears twice, non-consecutively.
    let dup = mk(vec![
        [0.02, 0.02],
        [0.18, 0.02],
        [0.18, 0.18],
        [0.1, 0.1],
        [0.02, 0.18],
        [0.1, 0.1],
    ]);
    assert!(!dup.contour_is_simple(), "duplicate vertex");
    // Edge (0.14,0)-(0.06,0) collinearly overlaps the bottom edge.
    let overlap = mk(vec![
        [0.02, 0.0],
        [0.18, 0.0],
        [0.18, 0.1],
        [0.14, 0.1],
        [0.14, 0.0],
        [0.06, 0.0],
        [0.06, 0.05],
        [0.08, 0.12],
    ]);
    assert!(!overlap.contour_is_simple(), "collinear overlap");
    // A genuinely simple outline still passes.
    let square = mk(vec![[0.0, 0.0], [0.2, 0.0], [0.2, 0.2], [0.0, 0.2]]);
    assert!(square.contour_is_simple(), "plain square");
}
#[test]
fn validate_bounds_expanded_contour_bore_interior_and_pitch() {
    // REVIEW.md round 1 item 3. Legit guides still validate.
    for pat in [
        RadialPattern::gear_guide(6),
        RadialPattern::gear_guide(12),
        RadialPattern::gear_guide(36),
        RadialPattern::cam_guide(0.09, 0.34),
        RadialPattern::wheel_guide(0.18),
    ] {
        assert!(pat.validate().is_ok(), "{:?}", pat.name);
    }
    // Expanded contour 20 × 36 = 720 > 512: rejected (the pad-freeze case).
    let mut big = RadialPattern::gear_guide(36);
    big.sector_points = (0..20).map(|k| polar(0.2, f64::from(k) * 3.0)).collect();
    assert!(big.validate().is_err(), "720-vertex contour");
    // 10^4-point sector at fold 36, the review's loaded-folio freeze case.
    let mut huge = RadialPattern::gear_guide(36);
    huge.sector_points = (0..10_000)
        .map(|k| polar(0.2, f64::from(k % 360)))
        .collect();
    assert!(huge.validate().is_err(), "10^4-point sector");
    // Just inside the bound validates: 14 × 36 = 504 ≤ 512.
    let mut edge = RadialPattern::gear_guide(36);
    edge.sector_points = (0..14).map(|k| polar(0.2, f64::from(k) * 0.7)).collect();
    assert!(edge.validate().is_ok(), "504-vertex contour");
    // A point inside the bore (r < bore_radius) is rejected.
    let mut inside = RadialPattern::gear_guide(12);
    inside.sector_points.push([inside.bore_radius * 0.5, 0.0]);
    assert!(inside.validate().is_err(), "bore-interior point");
    // pitch == bore is rejected (no points, so only this rule can fire).
    let mut eq = RadialPattern::gear_guide(12);
    eq.sector_points.clear();
    eq.bore_radius = eq.pitch_radius;
    assert!(eq.validate().is_err(), "pitch == bore");
    // And the load boundary enforces the same: a folio carrying the
    // bore-interior outline serializes but refuses to load back.
    let mut folio = Folio::blank("Bad");
    folio.sheets[0].outlines.push(inside);
    let ron = folio.to_ron().expect("serialize");
    assert!(
        Folio::from_ron(&ron).is_err(),
        "load rejects bore-interior point"
    );
}
#[test]
fn ron_with_a_nan_outline_is_rejected() {
    let bad = "(name: \"Bad\", sheets: [(name: \"S\", plane: Side, offset: 0.0, \
               guides: [], members: [], outlines: [(name: \"x\", kind: Gear, \
               symmetry: 12, pitch_radius: NaN, bore_radius: 0.03, \
               thickness: 0.05, sector_points: [])])])";
    assert!(Folio::from_ron(bad).is_err());
}
