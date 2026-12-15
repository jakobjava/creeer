//! Dig wear rate pins (GS-2 round 1): soft digging heads keep the
//! former raw-hardness rate; the severing path keeps its own former
//! 0.1 GPa floor. Split from dig_tests.rs for the 400-line limit.

use super::*;
use creeer_data::Data;

/// Round-1 blocker: soft digging heads keep the former raw-hardness
/// rate. The pre-GS-2 dig formula divided by the raw head hardness
/// with no floor, so a 60 MPa maul head (oak_green in the packs) and a
/// 24 MPa wood-law head wore at 1/H_raw. `head_wear`'s former 0.1 GPa
/// floor (the severing path's own) must not leak into digging: at
/// fixed energy/abrasion/excavation `dig::wear` equals the old formula
/// computed independently here, to 1e-12 relative. On the GS-2 HEAD
/// this failed at ~0.6× (60 MPa) and ~0.24× (24 MPa) of the old rate.
#[test]
fn soft_digging_heads_keep_the_former_raw_hardness_rate() {
    let energy = 100.0;
    let excavation = 150e6;
    // Minerals far harder than either head: abrasion 1.0 by the regimes.
    for head in [60e6, 24e6] {
        let got = wear(energy, head, [(12e9, 1.0)].into_iter(), excavation);
        let old_formula = 3e-3 * 1.0 * (excavation / REFERENCE) * energy / head;
        println!("head {head:.0} Pa: dig {got:.3e} m³, old formula {old_formula:.3e} m³");
        assert!(
            (got - old_formula).abs() <= 1e-12 * old_formula,
            "soft head {head} Pa: dig wear {got} vs old raw-hardness rate {old_formula}"
        );
    }
}

/// Round-1 blocker, other side: the severing path's former 0.1 GPa
/// wear floor is preserved at its own call site. A 35 MPa wooden
/// striker severing spruce is charged through `apply_contact` exactly
/// the former `E · 1e-12 / max(H/1e9, 0.1)`, to 1e-12 relative.
#[test]
fn soft_severing_head_keeps_the_former_wear_floor() {
    use crate::items::kit::Densities;
    use crate::items::{ContactProfile, Edge};
    use crate::solid::work::{Contact, apply_contact};
    use crate::solid::{FaceSurface, SolidBase, SolidBody};
    use creeer_math::glam::DVec3;

    let energy = 241.0;
    let head = 35e6;
    let densities = Densities::from_data(&Data::base()).expect("base pack");
    let law = densities.law("spruce_green").expect("spruce law");
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.15, 0.6),
            surface: FaceSurface::Natural,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    let hit = block
        .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let out = apply_contact(
        &mut block,
        &law,
        hit,
        &Contact {
            profile: ContactProfile::Wedge(Edge {
                angle: 25.0_f64.to_radians(),
                length: 0.09,
                radius: 1.0e-5,
            }),
            hardness_pa: head,
            friction: densities
                .friction("steel_s235", "spruce_green")
                .expect("steel pair"),
            aim_dir: DVec3::NEG_X,
            edge_dir: DVec3::Y,
            energy_j: energy,
            impulse_n_s: 0.0,
        },
    )
    .expect("the blow bites");
    assert!(out.removed_m3 > 0.0, "matter moved: wear is charged");
    let former = energy * 1e-12 / (head / 1e9).max(0.1);
    println!(
        "35 MPa severing head: wear {} m³, former floor {former:.3e} m³",
        out.wear_m3
    );
    assert!(
        (out.wear_m3 - former).abs() <= 1e-12 * former,
        "severing wear {} vs former floor {former}",
        out.wear_m3
    );
}
