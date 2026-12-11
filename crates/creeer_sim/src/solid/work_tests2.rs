//! Review-fix tests (ADR-0048 corrections): chip penetration against the
//! pre-0048 behaviour, glance/peel precedence in cleave orientation, no
//! minimum crack length, and no matter removed at zero energy (LAWS 3).

use super::*;
use crate::items::{ContactProfile, Edge};
use crate::solid::{FaceSurface, PlaneExtent, SolidBase, SolidHit, StemRing};
use creeer_math::det;
use creeer_math::glam::DVec3;

fn log30(bark: bool) -> SolidBody {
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
            bark,
            r#gen: crate::solid::STEM_GEN,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    )
}

fn side_hit(log: &SolidBody) -> SolidHit {
    log.raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit")
}

use crate::items::kit::Densities;
use creeer_materials::MatterLaw;

/// The shipped densities, once (laws and pairs come from pack data).
fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

fn law(id: &str) -> MatterLaw {
    base().law(id).expect("shipped law")
}

fn wedge_tool(edge: Edge, energy: f64) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(edge),
        hardness_pa: 6.0e9,
        energy_j: energy,
        friction: base()
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    }
}

const STEEL: Edge = Edge {
    angle: 25.0 * std::f64::consts::PI / 180.0,
    length: 0.09,
    radius: 1.0e-5,
};

/// One contact through the shared entry point, on a clone (plans never mutate
/// the caller's solid in these tests; the outcome carries the cut).
fn contact_cut(
    solid: &SolidBody,
    law: &MatterLaw,
    hit: SolidHit,
    aim: DVec3,
    edge: DVec3,
    tool: Contact,
) -> Result<WorkOutcome, &'static str> {
    apply_contact(
        &mut solid.clone(),
        law,
        hit,
        &Contact {
            aim_dir: aim,
            edge_dir: edge,
            ..tool
        },
    )
}

#[test]
fn chip_depth_matches_the_pre_0048_behaviour() {
    // The crushing law, recomputed independently from the law's own data:
    // p = 0.6·(E/σ_c)^(1/3) with σ_c chert's compressive strength in pack data
    // (300 MPa, geology/rocks.ron via `Densities::law`; this test formerly used
    // a synthetic 200 MPa stone). Depth is now also limited to a fifth of the
    // flake length the crack area allows (`making::knap`'s law at the law's
    // fracture energy 32 J/m²): at 8000 J that limit is ~177 mm, far above the
    // crushing depth, so the pre-0048 behaviour still governs here — the
    // reviewed inversion (E/(0.22σ))^(1/3) would give ~47 mm. Depth is read
    // from the plane's offset (0.4·p along the aim), the span from its extent.
    let rock = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    let law = law("chert");
    let hit = rock
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("rock hit");
    let energy = 8000.0;
    let tool = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: 7.0e9,
        energy_j: energy,
        friction: base().friction("chert", "chert").expect("chert pair"),
    };
    let plan = contact_cut(&rock, &law, hit, DVec3::NEG_X, DVec3::Y, tool).expect("chip");
    assert_eq!(plan.kind, WorkKind::Chip);
    let SolidCut::Plane {
        point,
        extent: Some(PlaneExtent {
            half_along: span, ..
        }),
        ..
    } = plan.cut
    else {
        panic!("chip plan must carry its span");
    };
    let recovered = (point - hit.point).dot(DVec3::NEG_X) / 0.4;
    let old_behaviour = 0.6 * det::cbrt(energy / law.f_c_par);
    let flake = (crate::making::INTO_CRACKS * energy / law.g_split / 1.6).sqrt();
    assert!(
        old_behaviour < 0.2 * flake,
        "crushing must govern here: {old_behaviour} vs flake limit {}",
        0.2 * flake
    );
    println!(
        "chip: recovered {recovered:.4} m, crush law {old_behaviour:.4} m, flake {flake:.3} m"
    );
    assert!((recovered - old_behaviour).abs() < 1e-9, "{recovered}");
    assert!(recovered < 0.03, "the inverted factor would give ≈0.047 m");
    // The span follows the fracture-area flake, clamped to the 0.14 m patch cap.
    assert_eq!(span, 0.14, "{span}");
}

#[test]
fn cleave_orientation_glances_peels_and_has_no_minimum_crack() {
    let log = log30(true);
    let hit = side_hit(&log);
    let mat = law("spruce_green");
    // Edge along the grain (Z), aim swung within the face plane (toward Y,
    // so the edge stays aligned after projection) on a fresh natural
    // surface: at 75° from the normal the blow is near-tangential and must
    // glance, not split; at 50° it still bites and cleaves.
    let slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.15, 0.6),
            surface: FaceSurface::Natural,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let slab_hit = slab
        .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("slab hit");
    let at75 = DVec3::new(
        -det::cos(75.0_f64.to_radians()),
        det::sin(75.0_f64.to_radians()),
        0.0,
    );
    let err = contact_cut(
        &slab,
        &mat,
        slab_hit,
        at75,
        DVec3::Z,
        wedge_tool(STEEL, 241.0),
    )
    .expect_err("75° cleave-orientation blow must glance");
    assert!(err.contains("glanced"), "{err}");
    let at50 = DVec3::new(
        -det::cos(50.0_f64.to_radians()),
        det::sin(50.0_f64.to_radians()),
        0.0,
    );
    let biting = contact_cut(
        &slab,
        &mat,
        slab_hit,
        at50,
        DVec3::Z,
        wedge_tool(STEEL, 241.0),
    )
    .expect("50° cleave-orientation blow bites");
    assert_eq!(biting.kind, WorkKind::Cleave);
    // Near-tangential (85°) on bark peels, in this orientation too.
    let at85 = DVec3::new(
        -det::cos(85.0_f64.to_radians()),
        det::sin(85.0_f64.to_radians()),
        0.0,
    );
    let peel =
        contact_cut(&log, &mat, hit, at85, DVec3::Z, wedge_tool(STEEL, 241.0)).expect("peel");
    assert_eq!(peel.kind, WorkKind::Peel);
    // Square cleave still cleaves, and a 2 J blow's crack is ~12 mm —
    // no 100 mm floor under the reach.
    let full = contact_cut(
        &log,
        &mat,
        hit,
        DVec3::NEG_X,
        DVec3::Z,
        wedge_tool(STEEL, 241.0),
    )
    .expect("square cleave");
    assert_eq!(full.kind, WorkKind::Cleave);
    let tiny = contact_cut(
        &log,
        &mat,
        hit,
        DVec3::NEG_X,
        DVec3::Z,
        wedge_tool(STEEL, 2.0),
    )
    .expect("tiny cleave");
    // The crack patch runs `reach` along the grain centred on the hit, so
    // its half-extent along the grain is reach/2 (ADR-0052 patch).
    let SolidCut::Plane {
        extent: Some(PlaneExtent { half_along, .. }),
        ..
    } = tiny.cut
    else {
        panic!("tiny cleave must carry its reach");
    };
    let reach = half_along * 2.0;
    println!("tiny cleave reach {reach:.4} m");
    assert!((0.006..=0.02).contains(&reach), "{reach}");
}

#[test]
fn zero_energy_removes_no_matter_in_any_profile() {
    let log = log30(true);
    let hit = side_hit(&log);
    let wood = law("spruce_green");
    let profiles = [
        ContactProfile::Auger {
            radius: 0.01,
            pitch: 0.02,
        },
        ContactProfile::Toothed {
            kerf: 0.0022,
            pitch: 0.008,
            length: 0.6,
            tip_radius: 0.0005,
        },
        ContactProfile::Wedge(STEEL),
    ];
    for profile in profiles {
        let zero = Contact {
            aim_dir: DVec3::ZERO,
            edge_dir: DVec3::ZERO,
            impulse_n_s: 0.0,
            profile,
            hardness_pa: 6.0e9,
            energy_j: 0.0,
            friction: base()
                .friction("steel_s235", "spruce_green")
                .expect("steel pair"),
        };
        assert!(
            contact_cut(&log, &wood, hit, DVec3::NEG_X, DVec3::Y, zero).is_err(),
            "{profile:?} at zero energy must remove nothing"
        );
    }
    // Blunt hammer on stone at zero energy likewise (was clamped to a
    // minimum chip depth before).
    let rock = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    let rock_hit = rock
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("rock hit");
    let zero_hammer = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: 7.0e9,
        energy_j: 0.0,
        friction: base().friction("chert", "chert").expect("chert pair"),
    };
    assert!(
        contact_cut(
            &rock,
            &law("chert"),
            rock_hit,
            DVec3::NEG_X,
            DVec3::Y,
            zero_hammer
        )
        .is_err()
    );
    // A merely tiny blow bites proportionally tiny: no minimum-depth clamp
    // lifts it to a visible bite (depth ∝ √E, here 1e-4 of full energy).
    let depth = |energy: f64| {
        let plan = contact_cut(
            &log,
            &wood,
            hit,
            DVec3::NEG_X,
            DVec3::Y,
            wedge_tool(STEEL, energy),
        )
        .expect("notch");
        match plan.cut {
            SolidCut::Wedge { depth, .. } => depth,
            _ => panic!("expected wedge"),
        }
    };
    let ratio = depth(241.0 * 1e-4) / depth(241.0);
    assert!((0.005..=0.02).contains(&ratio), "{ratio}");
}
