//! Drag-stroke pricing (ADR-00XX): `stroke_energy` is the travel-energy
//! entry a motion source prices one tick with — a saw's kerf resistance
//! (`u·kerf·depth`) and a pushed wedge's driving force, each capped by
//! the arms' force so feed emerges instead of a scripted rate.

use super::*;
use crate::items::kit::Densities;
use crate::items::{ContactProfile, Edge};
use crate::solid::{FaceSurface, SolidBase, SolidCut};
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

#[test]
fn a_saw_stroke_is_arm_capped_when_the_kerf_resists_harder() {
    let law: MatterLaw = base().law("spruce_c24").expect("spruce law");
    let saw = ContactProfile::Toothed {
        kerf: 0.0022,
        pitch: 0.008,
        length: 0.607,
        tip_radius: 0.0005,
    };
    // Resistance at 52 mm engagement: 83e6 · 0.0022 · 0.052 ≈ 9.5 kN,
    // far past a 575 N arm: the tick delivers the arm's force × travel.
    let capped = stroke_energy(&law, saw, 0.3, 0.052, 0.0, 0.008, 575.0);
    assert!(
        (capped - 575.0 * 0.008).abs() < 1e-12,
        "arm-capped tick: {capped} J"
    );
    // Thin stock resists less than the arm: the kerf law prices it.
    let thin = stroke_energy(&law, saw, 0.3, 0.001, 0.0, 0.008, 575.0);
    let expected = (law.u_saw * 0.0022 * 0.008 * 0.008).min(575.0 * 0.008);
    assert!(
        (thin - expected).abs() < 1e-9,
        "pitch-floored tick: {thin} vs {expected}"
    );
    // No travel, no energy.
    assert_eq!(stroke_energy(&law, saw, 0.3, 0.05, 0.0, 0.0, 575.0), 0.0);
}

#[test]
fn a_wedge_stroke_force_grows_with_the_bite() {
    let law: MatterLaw = base().law("spruce_c24").expect("spruce law");
    let adze = ContactProfile::Wedge(Edge {
        angle: 35.0_f64.to_radians(),
        length: 0.09,
        radius: 2.0e-5,
    });
    let shallow = stroke_energy(&law, adze, 0.3, 0.0001, 0.12, 0.0001, 575.0);
    let deep = stroke_energy(&law, adze, 0.3, 0.008, 0.12, 0.008, 575.0);
    assert!(shallow > 0.0, "a 0.1 mm bite still prices: {shallow} J");
    assert!(
        deep > shallow,
        "resistance grows with bite: {deep} vs {shallow}"
    );
    assert!(
        deep <= 575.0 * 0.008 + 1e-12,
        "never past the arm: {deep} J"
    );
    // Rotary and blunt profiles drag no stroke here (step 7 owns auger).
    let auger = ContactProfile::Auger {
        radius: 0.0125,
        pitch: 0.004,
    };
    assert_eq!(
        stroke_energy(&law, auger, 0.3, 0.01, 0.0, 0.008, 575.0),
        0.0
    );
}

/// Deferral evidence for the bearing-down knife scratch (ADR-00XX):
/// sizing honestly plans a ≤0.1 mm wedge groove for one slow stroke
/// tick's energy, but the clip culls removals below one dust cell
/// (`MIN_CELL_VOL`), so no groove materialises at that depth — the
/// scratch ships only when the clip gains a sub-cell dent form.
#[test]
fn a_scratch_sized_wedge_is_culled_below_cell_resolution() {
    let law: MatterLaw = base().law("spruce_c24").expect("spruce law");
    let mut slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.06, 0.026),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        law.density,
        Some(DVec3::X),
    );
    let hit = slab
        .raycast(DVec3::new(0.0, 0.0, 0.5), DVec3::NEG_Z, 1.0)
        .expect("top face");
    // One 0.1 mm stroke tick of a 28° knife edge at its priced force.
    let knife = ContactProfile::Wedge(Edge {
        angle: 28.0_f64.to_radians(),
        length: 0.055,
        radius: 1.5e-5,
    });
    let energy = stroke_energy(&law, knife, 0.3, 0.0001, 0.12, 0.0001, 575.0);
    let outcome = apply_contact(
        &mut slab,
        &law,
        hit,
        &Contact {
            profile: knife,
            hardness_pa: 6.0e9,
            friction: 0.3,
            aim_dir: DVec3::NEG_Z,
            edge_dir: DVec3::NEG_Y,
            energy_j: energy,
            impulse_n_s: 0.0,
        },
    )
    .expect("the contact sizes");
    match outcome.cut {
        SolidCut::Wedge { depth, .. } => assert!(
            depth > 0.0 && depth <= 0.0001,
            "sizing plans a positive ≤0.1 mm scratch groove: {depth} m"
        ),
        other => panic!("expected a wedge groove, got {other:?}"),
    }
    assert!(
        !outcome.changed,
        "but the clip culls it below cell resolution: nothing materialises"
    );
}
