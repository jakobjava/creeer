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
fn chip_sizing_from_fracture_energy() {
    // The chip is sized by fracture energy (W3-5), not the former
    // crushing depth 0.6·(E/σ_c)^(1/3): at 20 J that gave a 2.4 mm,
    // ~0.1 g chip, where measured hard-hammer flakes on chert are ~4 cm.
    // The crack-area law (CRACK_SHARE·E/G_c over two faces of L × 0.8 L
    // at chert's G_c = 32 J/m²) gives L = 4.4 cm at 20 J; the removed
    // volume band is the flake ellipsoid's 0.0838·L³ for L in 3..6 cm
    // (the former hand-making law's flake band). At 8000 J the solid's
    // own caps bind instead: at most a third of it, still one piece.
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
    let blow = |energy: f64| Contact {
        aim_dir: DVec3::NEG_X,
        edge_dir: DVec3::Y,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: 7.0e9,
        energy_j: energy,
        friction: base().friction("chert", "chert").expect("chert pair"),
    };
    let mut struck = rock.clone();
    let out = apply_contact(&mut struck, &law, hit, &blow(20.0)).expect("chip");
    assert!(matches!(
        out.cut,
        SolidCut::Plane {
            surface: FaceSurface::Flaked,
            ..
        }
    ));
    println!("20 J on chert removes {:.3e} m³", out.removed_m3);
    assert!(
        (2.3e-6..=1.8e-5).contains(&out.removed_m3),
        "a 20 J blow removes {} m³",
        out.removed_m3
    );
    assert_eq!(struck.components(&law).len(), 1, "the core stays one piece");
    assert!(struck.volume() < rock.volume());

    let mut struck = rock.clone();
    let out = apply_contact(&mut struck, &law, hit, &blow(8000.0)).expect("chip");
    assert!(
        out.removed_m3 <= rock.volume() / 3.0,
        "8000 J removes {} of {} m³",
        out.removed_m3,
        rock.volume()
    );
    assert_eq!(struck.components(&law).len(), 1, "still one piece");
}

#[test]
fn a_weak_blow_moves_almost_nothing() {
    // Formerly `a_weak_blow_only_bruises` in the hand-making tests: that
    // law returned None below its smallest flake. Through the sizing
    // there is no minimum any more — at 0.05 J the crack law plans a
    // ~2 mm flake and the clip moves almost nothing (below).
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
    let mut struck = rock.clone();
    let out = apply_contact(
        &mut struck,
        &law,
        hit,
        &Contact {
            aim_dir: DVec3::NEG_X,
            edge_dir: DVec3::Y,
            impulse_n_s: 0.0,
            profile: ContactProfile::Blunt { tip_radius: 0.01 },
            hardness_pa: 7.0e9,
            energy_j: 0.05,
            friction: base().friction("chert", "chert").expect("chert pair"),
        },
    )
    .expect("a weak blow still plans");
    // Bound from measurement, not the bare prism geometry (which plans
    // ~1e-9 m³ here): clipping a sub-mm prism shatters the lump's cell
    // into fragments, and those under MIN_CELL_VOL (5e-7 m³) are culled
    // as dust inside removed_volume. With the ellipsoid-volume bevel
    // (W3-5) the patch edges meet the diagonal faces and strand more
    // such fragments — measured 3.1e-6 m³. The fact stands, stated
    // against the rock: a weak blow moves under a thousandth of it.
    assert!(
        out.removed_m3 < 1e-3 * rock.volume(),
        "{} m³ of {} m³",
        out.removed_m3,
        rock.volume()
    );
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
    assert!(matches!(
        biting.cut,
        SolidCut::Plane {
            surface: FaceSurface::Split,
            ..
        }
    ));
    // Near-tangential (85°) on bark peels, in this orientation too.
    let at85 = DVec3::new(
        -det::cos(85.0_f64.to_radians()),
        det::sin(85.0_f64.to_radians()),
        0.0,
    );
    let peel =
        contact_cut(&log, &mat, hit, at85, DVec3::Z, wedge_tool(STEEL, 241.0)).expect("peel");
    assert!(matches!(peel.cut, SolidCut::Peel { .. }));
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
    assert!(matches!(
        full.cut,
        SolidCut::Plane {
            surface: FaceSurface::Split,
            ..
        }
    ));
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
