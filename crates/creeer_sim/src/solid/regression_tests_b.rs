//! Audit regression tests, part 2: M1 (bore/full-through extents), M3
//! (severance tolerances) and M8 (small sections and raycasts), split
//! from `regression_tests.rs` for the 400-line limit (ADR-0052).

use super::*;
use crate::items::{ContactProfile, Edge};
use creeer_math::glam::{DVec2, DVec3};

fn stem(radius: f64, half_len: f64, sides: u8) -> SolidBody {
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -half_len),
                    radius,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, half_len),
                    radius,
                },
            ],
            sides,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    )
}

fn hit_at(point: DVec3, normal: DVec3) -> SolidHit {
    SolidHit {
        distance: 0.0,
        point,
        normal,
        surface: FaceSurface::Bark,
        cell: 0,
    }
}

/// M1 (bore): no corner of the bore prism may lie outside the bit circle
/// the energy budget paid for. Flats at the radius put corners at
/// r / cos(pi/n), removing ~5% more than pi r^2 (8 sides). A through
/// bore's removed volume must not exceed the bit cylinder.
#[test]
fn m1_bore_never_cuts_wider_than_the_bit() {
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.25, 0.25, 0.25),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    let res = block.apply(SolidCut::Bore {
        point: DVec3::new(0.0, 0.0, -0.25),
        axis: DVec3::Z,
        radius: 0.03,
        depth: 0.55,
        sides: 8,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed);
    let cylinder = std::f64::consts::PI * 0.03 * 0.03 * 0.5;
    assert!(
        res.removed_volume <= cylinder * 1.001,
        "bore removed {} m3 from a {} m3 bit cylinder",
        res.removed_volume,
        cylinder
    );
    assert!(res.removed_volume > 0.8 * cylinder);
}

/// M1 (through): a cleave whose energy only pays for a 0.68 m run must
/// not split a 1.2 m log end to end through an infinite plane. The crack
/// stays local to the wedge and the log remains one piece.
#[test]
fn m1_cleave_run_is_bounded_by_the_energy_budget() {
    let mut log = stem(0.12, 0.6, 10);
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let wood = densities.law("spruce_green").expect("spruce law");
    let hit = hit_at(DVec3::new(0.12, 0.0, 0.0), DVec3::X);
    // The ring radius is the bark radius at this hit; the fabricated hit
    // sits on it (vertices lie slightly outside after H8's area scaling,
    // so nudge the point onto the area-exact surface is unnecessary:
    // plan_cut only reads the point and normal).
    let axe = WorkTool {
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness: 6.0e9,
        energy: 95.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let plan = plan_cut(&log, &wood, hit, DVec3::NEG_X, DVec3::Z, axe).expect("cleave");
    assert_eq!(plan.kind, WorkKind::Cleave);
    let res = log.apply(plan.cut);
    assert!(res.changed);
    // Infinite-plane kerf over the whole log: 0.0012 * 1.2 * 0.24 ~ 3.5e-4.
    assert!(
        res.removed_volume < 2.6e-4,
        "cleave removed {} m3, the whole-log plane would remove ~3.5e-4",
        res.removed_volume
    );
    assert_eq!(
        log.connected_components().len(),
        1,
        "a 0.68 m crack in a 1.2 m log must not sever it"
    );
}

/// M1 (saw): an axial rip with the blade along the log. The blade is
/// 0.607 m long; even at huge energy it cannot kerf the whole 1.2 m
/// length at once. The old code switched to an infinite plane at
/// `reach >= 0.45 * diagonal` and severed the log lengthwise.
#[test]
fn m1_saw_kerf_is_bounded_by_the_blade_patch() {
    let mut log = stem(0.12, 0.6, 10);
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let wood = densities.law("spruce_green").expect("spruce law");
    let hit = hit_at(DVec3::new(0.12, 0.0, 0.0), DVec3::X);
    let saw = WorkTool {
        profile: ContactProfile::Toothed {
            kerf: 0.0022,
            pitch: 0.008,
            length: 0.607,
            tip_radius: 0.008,
        },
        hardness: 6.0e9,
        energy: 2000.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let plan = plan_cut(&log, &wood, hit, DVec3::NEG_X, DVec3::Z, saw).expect("saw");
    assert_eq!(plan.kind, WorkKind::Saw);
    let res = log.apply(plan.cut);
    assert!(res.changed);
    // Infinite axial plane: 0.0022 * 1.2 * 0.24 ~ 6.3e-4 m3. The blade
    // patch (reach into the chord, blade length along the log) is at
    // most 0.0022 * 0.24 * 0.61 ~ 3.2e-4 m3.
    assert!(
        res.removed_volume < 4.5e-4,
        "saw removed {} m3, an infinite plane would remove ~6.3e-4",
        res.removed_volume
    );
    assert_eq!(
        log.connected_components().len(),
        1,
        "a 0.61 m blade cannot rip a 1.2 m log in one stroke"
    );
}

/// M3 (kerf): a 0.15 mm kerf geometrically severs a beam. The old
/// tolerances (0.2 mm touch gap, kerf floored at 0.2 mm) kept the two
/// halves one rigid floating body.
#[test]
fn m3_thin_kerf_severs_the_beam() {
    let mut beam = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.10, 1.0),
            surface: FaceSurface::Bark,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    let res = beam.apply(SolidCut::Plane {
        point: DVec3::ZERO,
        normal: DVec3::X,
        kerf: 0.00015,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed);
    assert_eq!(
        beam.connected_components().len(),
        2,
        "a severed beam must fall as two pieces"
    );
}

/// M3 (strand): a 0.8 mm^2 wooden strand across a joint is real material
/// (0.8 mm2 at green-wood tension is newtons of hold). It must count as
/// connected, not be discarded by a 1 mm^2 link threshold.
#[test]
fn m3_sub_mm2_strand_still_links_its_cells() {
    let a = super::shapes::cell_box(
        DVec3::new(0.0, 0.0, -0.5),
        DVec3::new(0.1, 0.1, 0.5),
        FaceSurface::CutWood,
    )
    .expect("cell a");
    // Shared face: 0.4 mm (x) by 2 mm (y) = 0.8 mm^2 at z = 0.
    let b = super::shapes::cell_box(
        DVec3::new(0.0, 0.0, 0.5),
        DVec3::new(0.0002, 0.001, 0.5),
        FaceSurface::CutWood,
    )
    .expect("cell b");
    let body = SolidBody::from_cells(vec![a, b], "spruce", 450.0, Some(DVec3::Z));
    assert_eq!(
        body.connected_components().len(),
        1,
        "the strand must hold the cells together"
    );
}

/// M8 (raycast): a ray starting inside a cell has no surface hit. The old
/// fallback invented a zero-distance hit on the nearest infinite plane,
/// which `plan_cut` then treated as a surface strike.
#[test]
fn m8_raycast_from_inside_a_cell_is_no_hit() {
    let block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(0.2),
            surface: FaceSurface::Bark,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    assert!(
        block.raycast(DVec3::ZERO, DVec3::X, 2.0).is_none(),
        "origin inside must not hit"
    );
    assert!(
        block.raycast(DVec3::ZERO, DVec3::ZERO, 2.0).is_none(),
        "zero direction must not hit"
    );
    // From outside it still hits, and from exactly on the surface going
    // in it still registers the contact at t = 0.
    assert!(
        block
            .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
            .is_some()
    );
    let on = block
        .raycast(DVec3::new(0.2, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("on-surface origin");
    assert!(on.distance < 1e-12, "on-surface hit at {}", on.distance);
}

/// M8 (section): a 6 mm twig section has det(J) ~ 1e-20 m^8, below the old
/// absolute 1e-18 gate, so an eccentric load silently lost its bending
/// moment (finite but axial-only utilisation). Bending must count at any
/// size: with the load at the rim the moment dominates the axial stress.
#[test]
fn m8_small_section_utilisation_counts_bending() {
    let twig = stem(0.003, 0.05, 12);
    let sec = twig
        .slice_section(DVec3::new(0.0, 0.0, 0.0), DVec3::Z)
        .expect("twig section");
    assert_eq!(sec.utilisation(0.0, DVec2::ZERO, 40e6, 25e6), 0.0);
    let weight = 5.0;
    let axial_only = weight / (25e6 * sec.area);
    let u = sec.utilisation(weight, DVec2::new(0.003, 0.0), 40e6, 25e6);
    assert!(u.is_finite(), "utilisation {u} must be finite");
    assert!(
        u > 1.8 * axial_only,
        "rim-loaded twig: utilisation {u} vs axial-only {axial_only} (bending lost?)"
    );
}

/// Blocker 1 (review 2): an end-grain cleave drives `into` parallel to
/// the grain, so offsetting the patch centre by `split_width/2` along
/// `into` slides it along the grain axis by more than its own half-reach
/// — the patch detaches from the strike point, cuts an enclosed slot
/// away from the hit, and repeat blows at the hit remove nothing. The
/// patch must stay centred on the hit along the grain (its depth
/// offset applies only across the grain).
#[test]
fn m1_end_grain_cleave_patch_stays_at_the_strike_point() {
    let mut log = stem(0.30, 0.6, 12);
    let intact = log
        .slice_section(DVec3::new(0.0, 0.0, 0.49), DVec3::Z)
        .expect("intact section");
    // End-grain strike: hit on the end face near z = 0.5, driven along -Z.
    let hit = SolidHit {
        distance: 0.0,
        point: DVec3::new(0.0, 0.0, 0.5),
        normal: DVec3::Z,
        surface: FaceSurface::CutWood,
        cell: 0,
    };
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let wood = densities.law("spruce_green").expect("spruce law");
    let axe = WorkTool {
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness: 6.0e9,
        energy: 95.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let plan = plan_cut(
        &log,
        &wood,
        hit,
        DVec3::NEG_Z,
        DVec3::X,
        axe,
    )
    .expect("end-grain cleave");
    assert_eq!(plan.kind, WorkKind::Cleave);
    let SolidCut::Plane {
        extent: Some(ext), ..
    } = &plan.cut
    else {
        panic!("a bounded cleave patch");
    };
    // Centre stays at the hit along the grain axis (reach ~0.28 m here,
    // split width ~0.6 m: the old centre sat ~0.3 m away along -Z).
    let along_off = (ext.center - hit.point).dot(ext.along);
    assert!(
        along_off.abs() < 1e-9,
        "patch centre slid {along_off} m along the grain from the hit"
    );
    let res = log.apply(plan.cut);
    assert!(res.changed && res.removed_volume > 0.0);
    // And the section just below the hit is actually cut (kerf across the
    // 0.6 m section: ~0.0012 * 0.6 m2 of area gone at z = 0.49).
    let cut_sec = log
        .slice_section(DVec3::new(0.0, 0.0, 0.49), DVec3::Z)
        .expect("cut section");
    assert!(
        cut_sec.area < intact.area - 0.0003,
        "section at the hit unchanged: {} vs intact {}",
        cut_sec.area,
        intact.area
    );
}

/// Blocker 4 migration: bytes written by the pre-0052 encoder (extent
/// flag 1: centre + scalar radius) still decode, to the oriented patch
/// the old clip built from them (square axes from the normal), and cut
/// exactly that patch. New bytes (flag 2) round-trip unchanged.
#[test]
fn legacy_plane_extent_bytes_decode_to_the_same_patch() {
    use creeer_math::codec::{Reader, Writer};
    // Hand-write the old encoding of a bounded kerf on a beam.
    let normal = DVec3::X;
    let mut w = Writer::new();
    w.u8(1); // SolidCut::Plane tag
    w.put(&DVec3::ZERO);
    w.put(&normal);
    w.f64(0.004); // kerf
    w.u8(1); // legacy extent flag
    w.put(&DVec3::ZERO);
    w.f64(0.09); // scalar radius (m)
    w.put(&FaceSurface::CutWood);
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    let cut: SolidCut = r.get().expect("legacy plane decodes");
    let SolidCut::Plane { extent, .. } = &cut else {
        panic!("a plane cut");
    };
    let e = extent.expect("bounded legacy patch");
    assert_eq!(e.center, DVec3::ZERO);
    assert_eq!(e.half_along, 0.09);
    assert_eq!(e.half_across, 0.09);
    assert_eq!(e.along, normal.any_orthonormal_vector());
    // It cuts the old square patch: kerf * (2r)^2 inside the beam face.
    let mut beam = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.10, 0.10, 1.0),
            surface: FaceSurface::Bark,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    let res = beam.apply(cut.clone());
    assert!(res.changed);
    let expected = 0.004 * 0.18 * 0.18;
    assert!(
        (res.removed_volume - expected).abs() < 1e-9,
        "removed {} want {expected}",
        res.removed_volume
    );
    // Re-encoded in the new format it decodes back to the same cut.
    let mut w = Writer::new();
    w.put(&cut);
    let bytes = w.finish();
    let mut r = Reader::new(&bytes);
    let back: SolidCut = r.get().expect("new plane decodes");
    assert_eq!(back, cut);
}
