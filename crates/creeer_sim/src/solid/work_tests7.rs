//! GS-2 (audit row 17): chip release keyed on the wedge groove's
//! geometry and its fracture budget, never on an outcome label — the
//! same groove produced via two edge profiles releases its chip
//! identically.

use super::*;
use crate::items::{ContactProfile, Edge};
use crate::solid::{FaceSurface, SolidBase, SolidHit, StemRing};
use creeer_math::glam::DVec3;

use crate::items::kit::Densities;
use creeer_materials::MatterLaw;

/// The shipped densities, once (laws and pairs come from pack data).
fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

fn wood_law(id: &str) -> MatterLaw {
    base().law(id).expect("shipped wood law")
}

/// A Ø300 mm bark-on stem, grain along +Z (as the sibling suites).
fn log30() -> SolidBody {
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    )
}

fn side_hit_at(log: &SolidBody, z: f64) -> SolidHit {
    log.raycast(DVec3::new(0.6, 0.0, z), DVec3::NEG_X, 2.0)
        .expect("side hit")
}

/// A square steel wedge blow: edge `length` (m) at `energy` (J), honed,
/// driven along -X across the grain at the side face through `z` (m).
fn blow(log: &mut SolidBody, law: &MatterLaw, z: f64, length: f64, energy: f64) -> WorkOutcome {
    let hit = side_hit_at(log, z);
    apply_contact(
        log,
        law,
        hit,
        &Contact {
            profile: ContactProfile::Wedge(Edge {
                angle: 25.0_f64.to_radians(),
                length,
                radius: 1.0e-5,
            }),
            hardness_pa: 6.0e9,
            friction: base()
                .friction("steel_s235", "spruce_green")
                .expect("steel pair"),
            aim_dir: DVec3::NEG_X,
            edge_dir: DVec3::Y,
            energy_j: energy,
            impulse_n_s: 0.0,
        },
    )
    .expect("the blow bites")
}

#[test]
fn a_wedge_groove_releases_its_chip_by_its_fracture_budget() {
    // Two edge profiles plan the same second groove: lengths 0.20 m and
    // 0.24 m both sit past the half-width cap (0.40 m), and the longer
    // edge's energy is scaled by the engaged-length ratio (0.24/0.20),
    // so the wedge-driving integral (depth² ∝ E/engaged) plans the
    // identical penetration. The strip between this groove and the one
    // 80 mm along the grain splits off in both runs — by the groove
    // geometry and the budget (law.g_split × split area, paid by the
    // fracture share of either blow), not by which profile cut it.
    let law = wood_law("spruce_green");
    let run = |second_length: f64, second_energy: f64| {
        let mut log = log30();
        // First groove, identical in both runs; alone it releases nothing.
        let first = blow(&mut log, &law, -0.04, 0.20, 241.0);
        assert!(first.chips.is_empty(), "a lone groove pops no chip");
        let second = blow(&mut log, &law, 0.04, second_length, second_energy);
        (log, second)
    };
    let (log_a, a) = run(0.20, 241.0);
    let (log_b, b) = run(0.24, 241.0 * 0.24 / 0.20);

    let wedge = |out: &WorkOutcome| match out.cut {
        SolidCut::Wedge {
            depth,
            half_angle,
            half_width,
            ..
        } => (depth, half_angle, half_width),
        ref other => panic!("expected a wedge groove, got {other:?}"),
    };
    let (depth_a, angle_a, width_a) = wedge(&a);
    let (depth_b, angle_b, width_b) = wedge(&b);
    assert_eq!(width_a, width_b, "same half-width past the cap");
    assert!(
        (depth_a - depth_b).abs() <= 1e-9 * depth_a,
        "same groove depth: {depth_a} vs {depth_b}"
    );
    assert!((angle_a - angle_b).abs() <= 1e-12, "{angle_a} vs {angle_b}");

    // Both budgets pay for the split: the smaller blow's fracture share
    // covers g_split × (split length × groove width) with room to spare.
    assert_eq!(
        a.chips.len(),
        1,
        "profile A releases the chip between grooves"
    );
    assert_eq!(b.chips.len(), 1, "profile B releases the same chip");
    let split_len = match a.chips[0] {
        SolidCut::Plane { kerf, .. } => kerf,
        ref other => panic!("expected the chip's split plane, got {other:?}"),
    };
    let need = law.g_split * split_len * 2.0 * width_a;
    println!("chip split {split_len:.3} m: need {need:.1} J of a 108 J budget");
    assert!(
        need < 0.45 * 241.0,
        "the fracture budget pays: need {need} J"
    );
    assert!(matches!(
        a.chips[0],
        SolidCut::Plane {
            surface: FaceSurface::Split,
            ..
        }
    ));

    // Identical release: same total removed (groove + chip) and the
    // same matter left, to the stated tolerance.
    assert!(
        (a.removed_m3 - b.removed_m3).abs() <= 1e-9 * a.removed_m3,
        "removed {} vs {}",
        a.removed_m3,
        b.removed_m3
    );
    assert!(
        (log_a.volume() - log_b.volume()).abs() <= 1e-9 * log_a.volume(),
        "volume {} vs {}",
        log_a.volume(),
        log_b.volume()
    );
    println!(
        "groove depth {depth_a:.4} m, removed {:.3e} m³, chip split {split_len:.3} m",
        a.removed_m3
    );
}
