//! Tool-work calibration, part 3 (ADR-0048): glancing blows, cleave-vs-notch
//! orientation and the bow-saw kerf, split from `work_tests.rs` for the
//! 400-line limit. Laws and pair friction come from pack data, as there.

use super::*;
use crate::items::Edge;
use crate::solid::{SolidBase, SolidHit, StemRing};
use creeer_math::glam::DVec3;

use crate::items::kit::Densities;
use creeer_materials::MatterLaw;

/// The shipped densities, once (every law and pair below comes from pack data).
fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

/// A shipped wood's law from data alone (spruce `f_c_perp` 1.8 MPa, oak 3.4 MPa:
/// Wood Handbook green values in `engineering.ron`).
fn wood_law(id: &str) -> MatterLaw {
    base().law(id).expect("shipped wood law")
}
/// Catalogue steel felling axe: 25° edge, 9 cm long, honed (10 µm), and the
/// 241 J its catalogue swing carries (`strike::swing` on `data/tools.ron`).
const STEEL_E: f64 = 241.0;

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

fn tool(edge: Edge, energy: f64, friction: f64) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: crate::items::ContactProfile::Wedge(edge),
        hardness_pa: 6.0e9,
        energy_j: energy,
        friction,
    }
}

/// The catalogue steel axe against workpiece `wood` (pair friction from data).
fn steel(wood: &str, energy: f64) -> Contact {
    tool(
        Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1.0e-5,
        },
        energy,
        base().friction("steel_s235", wood).expect("steel pair"),
    )
}

/// A used ground-stone axe: steeper macro edge (60°), shorter edge (7 cm),
/// a used ground radius (100 µm), and a made stone tool's swing energy
/// (~150 J; `trees/tests_cut.rs` measures 124 J effective for a bound
/// stone axe against the steel axe's 218 J).
fn notch_depth(plan: &WorkOutcome) -> f64 {
    match plan.cut {
        SolidCut::Wedge { depth, .. } => depth,
        _ => panic!("expected a wedge notch, got {:?}", plan.cut),
    }
}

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
fn a_shallow_blow_glances_off_instead_of_notching() {
    let log = log30(true);
    let hit = side_hit(&log);
    let mat = wood_law("spruce_green");
    // Ratio legs run under a bark-less copy of the law (seasoned timber
    // states no bark): under work-driven peel entry a 20° blow on bark
    // peels first, so cos^2 notch transfer is measured with the peel
    // branch ineligible; geometry/numbers/band unchanged (ADR-00XX).
    let mut bare = mat;
    bare.bark_thickness = None;
    bare.bark_separation = None;
    // 70° from the normal on a fresh natural surface: beyond the honed
    // across-grain glance threshold (≈65°, near-tangential). (On bark the
    // same blow peels instead — see work_tests2.)
    let slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.15, 0.6),
            surface: crate::solid::FaceSurface::Natural,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let slab_hit = slab
        .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("slab hit");
    let at70 = DVec3::new(
        -creeer_math::det::cos(70.0_f64.to_radians()),
        0.0,
        creeer_math::det::sin(70.0_f64.to_radians()),
    );
    let err = contact_cut(
        &slab,
        &mat,
        slab_hit,
        at70,
        DVec3::Y,
        steel("spruce_green", STEEL_E),
    )
    .expect_err("a 70° blow must glance off");
    assert!(err.contains("glanced"), "{err}");
    // At 20° it bites, and shallower than square by about cos²20°.
    let at20 = DVec3::new(
        -creeer_math::det::cos(20.0_f64.to_radians()),
        0.0,
        creeer_math::det::sin(20.0_f64.to_radians()),
    );
    let angled = notch_depth(
        &contact_cut(
            &log,
            &bare,
            hit,
            at20,
            DVec3::Y,
            steel("spruce_green", STEEL_E),
        )
        .unwrap(),
    );
    let square = notch_depth(
        &contact_cut(
            &log,
            &bare,
            hit,
            DVec3::NEG_X,
            DVec3::Y,
            steel("spruce_green", STEEL_E),
        )
        .unwrap(),
    );
    let ratio = angled / square;
    assert!((0.8..=0.97).contains(&ratio), "{ratio}");
}

#[test]
fn along_the_grain_it_cleaves_and_at_45_degrees_it_notches() {
    let log = log30(true);
    let hit = side_hit(&log);
    let mat = wood_law("spruce_green");
    // Edge parallel to the grain (Z): Mode-I split along the fibres.
    let cleave = contact_cut(
        &log,
        &mat,
        hit,
        DVec3::NEG_X,
        DVec3::Z,
        steel("spruce_green", STEEL_E),
    )
    .expect("cleave");
    assert!(matches!(
        cleave.cut,
        SolidCut::Plane {
            surface: crate::solid::FaceSurface::Split,
            ..
        }
    ));
    // Edge at 45° to the grain: still a cross-grain notch, not a split.
    let diag = DVec3::new(0.0, 1.0, 1.0).normalize();
    let notch = contact_cut(
        &log,
        &mat,
        hit,
        DVec3::NEG_X,
        diag,
        steel("spruce_green", STEEL_E),
    )
    .expect("45° notch");
    assert!(matches!(notch.cut, SolidCut::Wedge { .. }));
}

#[test]
fn a_bow_saw_stroke_removes_a_kerf_of_the_researched_size() {
    let data = creeer_data::Data::base();
    let tools = crate::tools::Recipe::all(&data).expect("tools");
    let bow = tools.iter().find(|t| t.name == "bow_saw").expect("bow_saw");
    // The spawned saw item's swing energy (its pieces swung by the same law;
    // ~67 J against the catalogue row's measured 74 J, inside the bands below).
    let bow_item = bow.item(base()).expect("saw item");
    let bow_swinging = bow_item.swinging().expect("swings");
    let energy = crate::strike::swing_of(
        bow_swinging.mass,
        bow_swinging.gyration,
        bow_swinging.carry,
        bow_swinging.strike,
    )
    .energy;
    let saw = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: bow_item.head().expect("saw head").contact(),
        hardness_pa: base().hardness(&bow.head_material).unwrap(),
        energy_j: energy,
        friction: base()
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let mut log = log30(true);
    let plan = contact_cut(
        &log,
        &wood_law("spruce_green"),
        side_hit(&log),
        DVec3::NEG_X,
        DVec3::Y,
        saw,
    )
    .expect("saw stroke");
    assert!(matches!(
        plan.cut,
        SolidCut::Plane {
            surface: crate::solid::FaceSurface::CutWood,
            ..
        }
    ));
    // The stroke's reach along `into` is its plane patch's long half-extent
    // doubled (the former guide line's length, now read off the cut itself).
    let reach = match &plan.cut {
        SolidCut::Plane {
            extent: Some(e), ..
        } => 2.0 * e.half_along,
        other => panic!("expected a bounded saw plane, got {other:?}"),
    };
    let removed = log.apply(plan.cut).removed_volume;
    println!("bow saw {energy:.0} J: reach {reach:.3} m, removed {removed:.3e} m³");
    assert!((0.015..=0.035).contains(&reach), "{reach}");
    assert!((3e-7..=6e-6).contains(&removed), "{removed}");
    // Strokes to saw the 30 cm log through: kerf volume ÷ volume per stroke,
    // with the stroke volume from the same specific energy (research §5:
    // ≈100–250 strokes for a Ø25 cm softwood log).
    let kerf_vol_total = 0.0022 * std::f64::consts::PI * 0.15 * 0.15;
    let per_stroke = energy / 60.0e6;
    let strokes = kerf_vol_total / per_stroke;
    assert!((70.0..=260.0).contains(&strokes), "{strokes}");
}

/// A used ground-stone axe contact (as in `work_tests.rs`'s `stone()`).
fn stone_tool() -> Contact {
    tool(
        Edge {
            angle: 60.0_f64.to_radians(),
            length: 0.07,
            radius: 1.0e-4,
        },
        150.0,
        base()
            .friction("chert", "spruce_green")
            .expect("stone pair"),
    )
}

/// T7 (W3-4): `apply_contact` reproduces the former `plan_cut` plans — steel
/// penetration in ADR-0048's band, the stone/steel removed-volume ratio, the
/// dull-edge ratio, saw-through and the cleave/peel/bore cut shapes — entry-point-only
/// re-pointing of the suite around this test, assertions unchanged.
#[test]
fn apply_contact_matches_the_old_plans() {
    let log = log30(true);
    let spruce = wood_law("spruce_green");
    let hit = side_hit(&log);
    // Steel penetration at the catalogue swing energy, in band.
    let steel_plan = contact_cut(
        &log,
        &spruce,
        hit,
        DVec3::NEG_X,
        DVec3::Y,
        steel("spruce_green", STEEL_E),
    )
    .expect("steel notch");
    assert!(matches!(steel_plan.cut, SolidCut::Wedge { .. }));
    let steel_depth = notch_depth(&steel_plan);
    assert!(
        (0.010..=0.020).contains(&steel_depth),
        "steel depth {steel_depth} m outside ADR-0048's 10-20 mm"
    );
    // Stone/steel removed-volume ratio in the literature band.
    let removed = |t: Contact| {
        let plan = contact_cut(&log, &spruce, hit, DVec3::NEG_X, DVec3::Y, t).expect("notch");
        let mut grown = log.clone();
        grown.apply(plan.cut).removed_volume
    };
    let ratio = removed(steel("spruce_green", STEEL_E)) / removed(stone_tool());
    assert!((2.5..=7.5).contains(&ratio), "stone/steel ratio {ratio}");
    // Saw kerf, cleave along grain and peel on grazing: kinds emerge, as before.
    let saw_plan = contact_cut(
        &log,
        &spruce,
        hit,
        DVec3::NEG_X,
        DVec3::Y,
        Contact {
            aim_dir: DVec3::ZERO,
            edge_dir: DVec3::ZERO,
            impulse_n_s: 0.0,
            profile: crate::items::ContactProfile::Toothed {
                kerf: 0.0022,
                pitch: 0.008,
                length: 0.607,
                tip_radius: 0.0005,
            },
            hardness_pa: 6.0e9,
            energy_j: 74.0,
            friction: base()
                .friction("steel_s235", "spruce_green")
                .expect("steel pair"),
        },
    )
    .expect("saw kerf");
    assert!(matches!(
        saw_plan.cut,
        SolidCut::Plane {
            surface: crate::solid::FaceSurface::CutWood,
            ..
        }
    ));
    let cleave_plan = contact_cut(
        &log,
        &spruce,
        hit,
        DVec3::NEG_X,
        DVec3::Z,
        steel("spruce_green", STEEL_E),
    )
    .expect("cleave");
    assert!(matches!(
        cleave_plan.cut,
        SolidCut::Plane {
            surface: crate::solid::FaceSurface::Split,
            ..
        }
    ));
    let graze = DVec3::new(-0.2, 0.0, 0.98).normalize();
    let peel_plan = contact_cut(
        &log,
        &spruce,
        hit,
        graze,
        DVec3::Y,
        steel("spruce_green", STEEL_E),
    )
    .expect("peel");
    assert!(matches!(peel_plan.cut, SolidCut::Peel { .. }));
}
