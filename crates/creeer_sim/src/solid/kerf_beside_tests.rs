//! A kerf gone on with a hair beside itself (a hand's strokes): what is not sawn stays whole.

use super::*;
use creeer_math::det;
use creeer_math::glam::DVec3;

/// A 0.32 m square of 22 mm spruce, its grain along x, and a saw's bite across its edge at `x`,
/// leant `leant` (rad), from `from` deep to `to` deep.
fn bite(x: f64, leant: f64, (from, to): (f64, f64)) -> SolidCut {
    let (s, c) = det::sin_cos(leant);
    let (into, normal) = (DVec3::new(s, 0.0, -c), DVec3::new(c, 0.0, s));
    let half = 0.5 * (to - from + 2e-3);
    let top = DVec3::new(x, 0.0, 0.16) + into * from;
    SolidCut::Kerf {
        point: top,
        normal,
        kerf: 0.002,
        extent: PlaneExtent {
            center: top + into * (half - 2e-3),
            along: into,
            half_along: half,
            across: DVec3::Y,
            half_across: 0.013,
        },
        surface: FaceSurface::CutWood,
    }
}

/// Every new stroke lay some hundredths of a millimetre beside the last: the strip between was
/// dropped as dust as long as the piece is, not as deep as the saw had gone, and the piece came
/// apart under the saw with 18 cm of it still to cut (2026-12-26).
#[test]
fn a_kerf_gone_on_with_beside_itself_parts_nothing_under_it() {
    for (leant, aside) in [
        (0.0, 5e-5),
        (0.0, -5e-5),
        (0.3, 3e-5),
        (-0.3, 1e-4),
        (0.5, 2e-6),
    ] {
        let block = SolidBase::Box {
            half: DVec3::new(0.16, 0.011, 0.16),
            surface: FaceSurface::CutWood,
        };
        let mut s = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
        let whole = s.volume();
        let mut deep = 0.0;
        for k in 0..60 {
            let x = aside * f64::from([0, 1, 0, 2, -1, 1][k % 6]);
            s.apply(bite(x, leant, (deep, deep + 0.002)));
            deep += 0.002;
            let parts = s.components_with_law(None).len();
            assert_eq!(
                parts, 1,
                "leant {leant}, {aside} m beside: apart at {deep:.3} m"
            );
        }
        let gone = whole - s.volume();
        let sawn = deep * 0.022 * 0.002;
        assert!(
            (gone / sawn - 1.0).abs() < 0.15,
            "took {gone:.2e} m3, sawed {sawn:.2e}"
        );
        assert!(s.cells().len() <= 12, "{} cells", s.cells().len());
    }
}

/// Farther beside, and turned a little, it cuts a wider kerf, and still parts nothing under it.
#[test]
fn a_kerf_that_wanders_parts_nothing_under_it() {
    for (leant, aside) in [(0.0, 3.5e-4), (0.3, 6e-4), (-0.5, 9e-4)] {
        let block = SolidBase::Box {
            half: DVec3::new(0.16, 0.011, 0.16),
            surface: FaceSurface::CutWood,
        };
        let mut s = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
        let mut deep = 0.0;
        for k in 0..60 {
            let j = f64::from([0, 1, 0, 2, -1, 1][k % 6]);
            s.apply(bite(aside * j, leant + 2e-3 * j, (deep, deep + 0.002)));
            deep += 0.002;
            let parts = s.components_with_law(None).len();
            assert_eq!(
                parts, 1,
                "leant {leant}, {aside} m beside: apart at {deep:.3} m"
            );
        }
        println!("leant {leant}: {} cells", s.cells().len());
    }
}

/// Whoever is told of it saws the same: the cut comes over whole.
#[test]
fn a_kerf_gone_on_with_comes_over_whole() {
    let cut = bite(0.02, 0.3, (0.01, 0.012));
    let mut w = creeer_math::codec::Writer::new();
    w.put(&cut);
    let bytes = w.finish();
    let mut r = creeer_math::codec::Reader::new(&bytes);
    assert_eq!(r.get::<SolidCut>().expect("read"), cut);
}

/// Two cuts leant to each other part the wedge between them when they meet, not before: the bridge
/// left under it is wood, however small. (Under 2 cm3 it went as dust: a gap's wedge came off with
/// the saw 9 mm from through; the user, 2026-12-26: "like a teleportation".)
#[test]
fn a_wedge_comes_off_when_the_cuts_meet_not_before() {
    for (leant, apart) in [(0.26, 0.02), (0.4, 0.03), (0.15, 0.012)] {
        let block = SolidBase::Box {
            half: DVec3::new(0.16, 0.011, 0.16),
            surface: FaceSurface::CutWood,
        };
        let mut s = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
        let (sin, cos) = det::sin_cos(leant);
        // (Along the blade from the top to where the middles of the two cuts cross.)
        let meet = apart / sin;
        let past = meet + 0.004;
        let mut deep = 0.0;
        while deep < past {
            s.apply(bite(-apart, leant, (deep, deep + 1e-3)));
            deep += 1e-3;
        }
        let mut deep = 0.0;
        while s.components_with_law(None).len() == 1 {
            assert!(deep < past, "never came off");
            s.apply(bite(apart, -leant, (deep, deep + 1e-3)));
            deep += 1e-3;
        }
        // (The kerf's own width is met sooner.)
        let early = (meet - deep) - 0.002 / sin * cos.max(0.5);
        println!("leant {leant}: apart {:.1} mm before", 1e3 * (meet - deep));
        assert!(early < 1.5e-3, "leant {leant}: {early:.4} m too early");
    }
}

/// In a gap a finger wide the face pressed on is found, not the back of what stands across from it:
/// looked for from farther off, the next tooth was met first, and a knife on a cog's tooth had no
/// line, stuck and took nothing (ADR-0150).
#[test]
fn a_face_in_a_narrow_gap_is_found_from_within_it() {
    let mut blank = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.16, 0.011, 0.16),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        420.0,
        Some(DVec3::X),
    );
    for (x, leant) in [(-0.02, 0.3), (0.02, -0.3)] {
        blank.apply(bite(x, leant, (0.0, 0.08)));
    }
    let mut parts = blank.components_with_law(None);
    parts.sort_by(|a, b| b.mass().total_cmp(&a.mass()));
    assert_eq!(parts.len(), 2, "no wedge");
    let rest = &parts[0];
    let (s, c) = det::sin_cos(0.3);
    let (down, into) = (DVec3::new(s, 0.0, -c), DVec3::new(-c, 0.0, -s));
    for deep in [0.01, 0.03, 0.05, 0.06] {
        let on = DVec3::new(-0.02, 0.0, 0.16) + down * deep + into * 0.001;
        for off in [0.0, -3e-4, 2e-3] {
            let hit = rest.face_at(on + into * off, into, 0.03).expect("the face");
            assert!(hit.normal.dot(into) < -0.999, "{deep} deep: {hit:?}");
            assert!(
                (hit.point - on).dot(into).abs() < 3e-4,
                "{deep} deep: {hit:?}"
            );
        }
    }
}

/// A file's cut: 5 mm wide, 0.4 mm deep, at `x`, its floor `deep` down, held `askew` (rad).
fn filed(x: f64, deep: f64, askew: f64) -> SolidCut {
    let half = 0.5 * (0.4e-3 + 2e-3);
    let (s, c) = det::sin_cos(askew);
    let into = DVec3::new(s, 0.0, -c);
    let start = DVec3::new(x, 0.0, 0.16 - deep + 0.4e-3);
    SolidCut::Kerf {
        point: start,
        normal: DVec3::new(c, 0.0, s),
        kerf: 0.005,
        extent: PlaneExtent {
            center: start + into * (half - 2e-3),
            along: into,
            half_along: half,
            across: DVec3::Y,
            half_across: 0.013,
        },
        surface: FaceSurface::CutWood,
    }
}

/// Filing down what two crossed cuts left standing takes that, and parts nothing beside or under it.
/// (A film between two of its cuts went as dust, and the tooth that stood on it came off.)
#[test]
fn a_file_parts_nothing_beside_or_under_what_it_files() {
    for (askew, step) in [
        (0.0, 0.07e-3),
        (1e-3, 0.06e-3),
        (-1e-3, 0.13e-3),
        (0.01, 0.31e-3),
    ] {
        let block = SolidBase::Box {
            half: DVec3::new(0.16, 0.011, 0.16),
            surface: FaceSurface::CutWood,
        };
        let mut s = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
        s.apply(bite(-0.026, 0.3, (0.0, 0.108)));
        s.apply(bite(0.026, -0.3, (0.0, 0.108)));
        let mut parts = s.components_with_law(None);
        parts.sort_by(|a, b| b.mass().total_cmp(&a.mass()));
        let mut s = parts.swap_remove(0);
        let (mut deep, mut k) = (0.080, 0_i32);
        while deep < 0.104 {
            let phase = f64::from(k % 40) / 40.0;
            let x = 5e-3 * (4.0 * (phase - 0.5).abs() - 1.0) * 0.5;
            s.apply(filed(x, deep, askew));
            (deep, k) = (deep + step, k + 1);
            let parts = s.components_with_law(None).len();
            assert_eq!(parts, 1, "askew {askew}: apart {deep} m down");
        }
        println!("askew {askew}: {k} cuts, {} cells", s.cells().len());
    }
}

/// What a file or a saw takes at the edge of a small piece is what is under it, not the layer beside:
/// that was split off with the cut's floor, thin, and went as fuzz.
#[test]
fn a_cut_at_the_edge_leaves_the_layer_beside_it() {
    for (kerf, over) in [
        (0.005, 1.4e-3),
        (0.005, 0.8e-3),
        (0.0022, 1.4e-3),
        (0.0022, 0.8e-3),
    ] {
        let block = SolidBase::Box {
            half: DVec3::new(0.022, 0.011, 0.02),
            surface: FaceSurface::CutWood,
        };
        let mut s = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
        let whole = s.volume();
        let start = DVec3::new(0.022 - over + 0.5 * kerf, 0.0, 0.02);
        let half = 0.5 * (0.4e-3 + 2e-3);
        s.apply(SolidCut::Kerf {
            point: start,
            normal: DVec3::X,
            kerf,
            extent: PlaneExtent {
                center: start + DVec3::NEG_Z * (half - 2e-3),
                along: DVec3::NEG_Z,
                half_along: half,
                across: DVec3::Y,
                half_across: 0.013,
            },
            surface: FaceSurface::CutWood,
        });
        let (gone, under) = (whole - s.volume(), over * 0.022 * 0.4e-3);
        println!(
            "{kerf} wide, {over} over the edge: {:.2} of what is under it",
            gone / under
        );
        assert!(
            (gone / under - 1.0).abs() < 0.05,
            "{gone:e} of {under:e} m3"
        );
    }
}
