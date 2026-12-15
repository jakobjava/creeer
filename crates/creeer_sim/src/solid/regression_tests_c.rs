//! Audit regression test M1 end-grain cleave (ADR-0052), split from
//! `regression_tests_b.rs` for the 400-line limit.

use super::*;
use crate::items::{ContactProfile, Edge};
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

/// Blocker 1 (review 2): an end-grain cleave drives `into` parallel to
/// the grain, so offsetting the patch centre by `split_width/2` along
/// `into` slides it along the grain axis by more than its own half-reach
/// — the patch detaches from the strike point, cuts an enclosed slot
/// away from the hit, and repeat blows at the hit remove nothing. The
/// patch must stay centred on the hit along the grain (its depth
/// offset applies only across the grain).
/// The shipped pack's densities (spruce `f_c_perp` 1.8 MPa: the old `WorkMaterial::wood(1.8e6)`).
fn spruce_data() -> &'static crate::items::kit::Densities {
    static BASE: std::sync::OnceLock<crate::items::kit::Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack")
    })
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
fn m1_end_grain_cleave_patch_stays_at_the_strike_point() {
    let mut log = super::regression_tests_b::stem(0.30, 0.6, 12);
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
    let axe = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: 95.0,
        friction: spruce_data()
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let plan = contact_cut(
        &log,
        &spruce_data().law("spruce_green").expect("spruce law"),
        hit,
        DVec3::NEG_Z,
        DVec3::X,
        axe,
    )
    .expect("end-grain cleave");
    assert!(matches!(
        plan.cut,
        SolidCut::Plane {
            surface: FaceSurface::Split,
            ..
        }
    ));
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
