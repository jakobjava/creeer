//! T03 step B (audit rows 33, 36): the bite and flake geometry reads its numbers
//! from the material's law, not from code constants. Shipped laws carry the values
//! the constants held; a made-up law whose fields differ moves the outcome.

use super::*;
use crate::items::kit::Densities;
use crate::items::{ContactProfile, Edge};
use crate::solid::{FaceSurface, PlaneExtent, SolidBase, SolidHit};
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

fn same(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-12, "got {got}, want {want}");
}

fn steel(wood: &str) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1.0e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: 241.0,
        friction: base().friction("steel_s235", wood).expect("steel pair"),
    }
}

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
fn shipped_laws_carry_the_values_the_code_used_to_hold() {
    let spruce = base().law("spruce_green").expect("spruce law");
    same(spruce.bite_across, 1.84);
    same(spruce.bite_with_grain, 2.45);
    let chert = base().law("chert").expect("chert law");
    same(chert.flake_thick_share, 0.2);
    same(chert.flake_aspect, 0.8);
    same(chert.flake_plane_tilt, 0.55);
    same(chert.flake_extent_cap, 0.6);
    same(chert.flake_patch_factor, 0.79);
}

/// A made-up wood law (spruce with a larger across-grain bite): the 70° blow that
/// glances off the shipped spruce (work_tests3) now bites, so the bite is the law's.
#[test]
fn a_made_up_bite_law_moves_the_glance_threshold() {
    let slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.15, 0.6),
            surface: FaceSurface::Natural,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let hit = slab
        .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("slab hit");
    let at70 = DVec3::new(
        -creeer_math::det::cos(70.0_f64.to_radians()),
        0.0,
        creeer_math::det::sin(70.0_f64.to_radians()),
    );
    let shipped = base().law("spruce_green").expect("spruce law");
    let err = contact_cut(&slab, &shipped, hit, at70, DVec3::Y, steel("spruce_green"))
        .expect_err("the shipped bite glances a 70° blow");
    assert!(err.contains("glanced"), "{err}");

    let mut made_up = shipped;
    made_up.bite_across = 50.0;
    contact_cut(&slab, &made_up, hit, at70, DVec3::Y, steel("spruce_green"))
        .unwrap_or_else(|e| panic!("the made-up bite must bite at 70°: {e}"));
}

/// Kerf, plane normal and half-span of the flaked chip one 20 J blunt blow takes
/// from a chert lump under `law`.
fn chip_on(law: &MatterLaw) -> (f64, DVec3, f64) {
    let rock = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    let hit = rock
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("rock hit");
    let blow = Contact {
        aim_dir: DVec3::NEG_X,
        edge_dir: DVec3::Y,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.01 },
        hardness_pa: 7.0e9,
        energy_j: 20.0,
        friction: base().friction("chert", "chert").expect("chert pair"),
    };
    let out = apply_contact(&mut rock.clone(), law, hit, &blow)
        .unwrap_or_else(|e| panic!("the chip plans: {e}"));
    match out.cut {
        SolidCut::Plane {
            kerf,
            normal,
            extent: Some(PlaneExtent {
                half_along: span, ..
            }),
            ..
        } => (kerf, normal, span),
        other => panic!("expected a bounded chip plane, got {other:?}"),
    }
}

/// Each flake field moves its own part of the chip, and nothing else: doubling
/// the thick share doubles the kerf, doubling the patch factor doubles the span,
/// and a larger plane tilt turns the chip's normal.
#[test]
fn a_made_up_flake_law_moves_the_chip_geometry() {
    let chert = base().law("chert").expect("chert law");
    let (kerf, normal, span) = chip_on(&chert);

    let mut thick = chert;
    thick.flake_thick_share = 0.4;
    let (kerf2, normal2, span2) = chip_on(&thick);
    assert!((kerf2 / kerf - 2.0).abs() < 1e-9, "{kerf2} vs {kerf}");
    assert!(
        (normal2 - normal).length() < 1e-12,
        "thickness keeps the plane"
    );
    assert!((span2 - span).abs() < 1e-12, "thickness keeps the span");

    let mut patch = chert;
    patch.flake_patch_factor = 1.58;
    let (_, _, span3) = chip_on(&patch);
    assert!((span3 / span - 2.0).abs() < 1e-9, "{span3} vs {span}");

    let mut tilt = chert;
    tilt.flake_plane_tilt = 1.5;
    let (_, normal4, _) = chip_on(&tilt);
    assert!(
        (normal4 - normal).length() > 1e-3,
        "tilt turns the chip plane"
    );
}
