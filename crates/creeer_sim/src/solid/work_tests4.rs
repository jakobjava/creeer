//! Hand-work calibration for the cog slab (G3.1 phase 2 step 0,
//! ADR-0044 addendum): the shipped woods' sawing/boring specific energies
//! must follow ADR-0048's across-scaling and sit inside the measured bands
//! of `docs/research/tool-work-calibration.md` §5 — gross hand-sawing
//! energy (the contact receives gross stroke work at the handle) and net
//! drilling energy at the bit (a rotary contact receives τ·Δθ).

use creeer_materials::MatterLaw;

use super::*;
use crate::items::Edge;
use crate::solid::{FaceSurface, PlaneExtent, SolidBase, SolidHit, StemRing};
use creeer_math::det;
use creeer_math::glam::DVec3;

use crate::items::kit::Densities;

/// The shipped densities, once (every law below comes from pack data).
fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

fn wood_law(id: &str) -> MatterLaw {
    base().law(id).expect("shipped wood law")
}

#[test]
fn seasoned_spruce_cutting_energies_follow_adr0048_across_scaling() {
    // ADR-0048 decision 4: u_saw = (100/3)·across and u_bore = 8.3·across,
    // with `across` the law's compression across the grain (spruce green
    // 1.8 MPa gives the anchors 60 / 15 MJ/m³). Every shipped wood row is
    // scaled from those anchors by its own across value (oak 3.4 MPa ->
    // 113 / 28, birch 1.9 -> 63 / 16); seasoned spruce C24 (across 2.5 MPa)
    // must follow the same law instead of carrying independent estimates.
    // Tolerance covers the whole-MJ/m³ rounding of the RON rows.
    for id in [
        "spruce_c24",
        "spruce_green",
        "pine_green",
        "birch_green",
        "oak_green",
    ] {
        let law = wood_law(id);
        let expect_saw = (100.0 / 3.0) * law.f_c_perp;
        let expect_bore = 8.3 * law.f_c_perp;
        println!(
            "{id}: across {:.2} MPa, u_saw {:.1} (expect {:.1}), \
             u_bore {:.1} (expect {:.1}) MJ/m³",
            law.f_c_perp / 1.0e6,
            law.u_saw / 1.0e6,
            expect_saw / 1.0e6,
            law.u_bore / 1.0e6,
            expect_bore / 1.0e6,
        );
        assert!(
            (law.u_saw / expect_saw - 1.0).abs() <= 0.06,
            "{id} u_saw {} vs across-scaled {expect_saw}",
            law.u_saw
        );
        assert!(
            (law.u_bore / expect_bore - 1.0).abs() <= 0.06,
            "{id} u_bore {} vs across-scaled {expect_bore}",
            law.u_bore
        );
    }
}

#[test]
fn cog_slab_saw_and_bore_energies_are_in_the_measured_bands() {
    // The phase-2 worked example (research §1.8): a Ø62 mm axle bore
    // through a 52 mm seasoned-spruce slab, and the sawn outline kerf
    // (0.95 m path × 2.2 mm kerf × 52 mm thick).
    let law = wood_law("spruce_c24");
    let bore_vol = std::f64::consts::PI * 0.031 * 0.031 * 0.052;
    let bore_e = bore_vol * law.u_bore;
    // Net specific energy at the bit: calibration §5 power-drilling band
    // for softwood, 15–45 MJ/m³ (a rotary contact delivers τ·Δθ at the bit,
    // the net cutting work — not the gross human cycle).
    assert!(
        (15.0e6..=45.0e6).contains(&law.u_bore),
        "spruce_c24 u_bore {:.1} MJ/m³ outside net drilling band 15–45",
        law.u_bore / 1.0e6
    );
    // Brace consistency: an auger lead screw advances a few mm per turn
    // (estimate: the screw thread on a brace bit is a few turns over a
    // centimetre of shank), so 52 mm is roughly 13–26 turns; at the pack
    // specific energy the mean torque per turn must stay within what two
    // hands on a brace deliver to a large bit (tens of N·m, not hundreds).
    let pitch_est = 0.003;
    let turns = 0.052 / pitch_est;
    let torque = bore_e / (turns * std::f64::consts::TAU);
    println!(
        "Ø62×52 mm bore in spruce_c24: E {bore_e:.0} J over ~{turns:.0} turns \
         (3 mm pitch estimate) -> τ {torque:.1} N·m"
    );
    assert!((10.0..=45.0).contains(&torque), "brace torque {torque} N·m");

    // Gross hand-sawing band (calibration §5: cutting stroke 20–60 MJ/m³
    // dry softwood, gross human input incl. return stroke and kerf
    // friction 40–150). The contact layer receives gross stroke work, so
    // the gross band is the yardstick for `u_saw`.
    let kerf_vol = 0.95 * 0.0022 * 0.052;
    let saw_e = kerf_vol * law.u_saw;
    println!(
        "outline kerf {:.2e} m³ at u_saw {:.1} MJ/m³ -> {saw_e:.0} J",
        kerf_vol,
        law.u_saw / 1.0e6
    );
    assert!(
        (40.0e6..=150.0e6).contains(&law.u_saw),
        "spruce_c24 u_saw {:.1} MJ/m³ outside gross hand-saw band 40–150",
        law.u_saw / 1.0e6
    );

    // Oak the same way (calibration §5 oak gross band 80–250 MJ/m³; the
    // spruce->oak bore ratio follows the across ratio 3.4/1.8 ≈ 1.9).
    let oak = wood_law("oak_green");
    assert!(
        (80.0e6..=250.0e6).contains(&oak.u_saw),
        "oak_green u_saw {:.1}",
        oak.u_saw / 1.0e6
    );
    let bore_ratio = oak.u_bore / wood_law("spruce_green").u_bore;
    assert!(
        (1.5..=2.3).contains(&bore_ratio),
        "oak/spruce u_bore {bore_ratio}"
    );
}

/// GS-4 (audit row 34): continuous grain-angle sizing. A 30 cm log, grain
/// along Z, struck square (-X) by the catalogue steel axe (241 J), the edge
/// turned in the YZ plane by `deg` from the grain.
fn gs4_log() -> SolidBody {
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

fn gs4_blow(log: &SolidBody, hit: SolidHit, wood: &str, edge_from_grain_deg: f64) -> WorkOutcome {
    let th = edge_from_grain_deg.to_radians();
    let edge = DVec3::new(0.0, det::sin(th), det::cos(th));
    apply_contact(
        &mut log.clone(),
        &wood_law(wood),
        hit,
        &Contact {
            aim_dir: DVec3::NEG_X,
            edge_dir: edge,
            impulse_n_s: 0.0,
            profile: crate::items::ContactProfile::Wedge(Edge {
                angle: 25.0_f64.to_radians(),
                length: 0.09,
                radius: 1.0e-5,
            }),
            hardness_pa: 6.0e9,
            energy_j: 241.0,
            friction: base().friction("steel_s235", wood).unwrap(),
        },
    )
    .expect("square blow bites")
}

#[test]
fn blows_at_44_and_46_degrees_remove_near_equal_matter() {
    // GS-4 step 0 (measured on the tip, 241 J steel on a 30 cm spruce log):
    // the former flip `grain_align > 0.72` sits at acos(0.72) = 43.95 deg, so
    // the nominal 44/46 pair both wedge on the tip (removed 5.27e-6 and
    // 5.09e-6 m3, 3.5% apart) and cannot detect the flip. The pair that
    // straddles the actual threshold is 43/45: on the tip 43 deg splits
    // (4.42e-4 m3 removed) and 45 deg wedges (5.18e-6 m3) -- |delta|/mean
    // = 195%. This test keeps the brief's name but strikes at 43/45 deg.
    // eps = 0.15: >7x the wedge-side variation measured across 44-46 deg on
    // the tip (~2% per degree of edge turn on the round log) and 13x below
    // the tip's step, so it fails on the tip and must pass on the
    // continuous law.
    let log = gs4_log();
    let hit = log
        .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let at43 = gs4_blow(&log, hit, "spruce_green", 43.0);
    let at45 = gs4_blow(&log, hit, "spruce_green", 45.0);
    println!(
        "43 deg: removed {:.3e} m3 ({:?}); 45 deg: removed {:.3e} m3 ({:?})",
        at43.removed_m3,
        std::mem::discriminant(&at43.cut),
        at45.removed_m3,
        std::mem::discriminant(&at45.cut)
    );
    let mean = 0.5 * (at43.removed_m3 + at45.removed_m3);
    let rel = (at43.removed_m3 - at45.removed_m3).abs() / mean;
    assert!(rel <= 0.15, "|delta|/mean = {rel} (eps 0.15 from step 0)");
    // The literal 44/46 pair stays near-equal too (both sides of today's
    // nominal mid-angle remove within the same band).
    let at44 = gs4_blow(&log, hit, "spruce_green", 44.0);
    let at46 = gs4_blow(&log, hit, "spruce_green", 46.0);
    let mean2 = 0.5 * (at44.removed_m3 + at46.removed_m3);
    let rel2 = (at44.removed_m3 - at46.removed_m3).abs() / mean2;
    assert!(rel2 <= 0.15, "44/46 |delta|/mean = {rel2}");
}

#[test]
fn gs4_endpoint_pins_match_the_tip() {
    // Step-0 pins on the tip (241 J steel, 30 cm log, square blow): spruce
    // wedge depth 0.0153 m at 90 deg, split half-reach 0.659 m at 0 deg;
    // oak 0.0111 m / 0.549 m. Bands are +/-5% around those measured values:
    // the bite lerp is exact at both endpoints and Hankinson compression
    // at a 90 deg drive is f_c_perp, so neither endpoint may move (ADR-0071
    // GS-4 addendum records the tip numbers).
    let log = gs4_log();
    let hit = log
        .raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    for (wood, depth_band, half_band) in [
        ("spruce_green", 0.0145..=0.0161, 0.626..=0.692),
        ("oak_green", 0.0105..=0.0117, 0.522..=0.577),
    ] {
        let across = gs4_blow(&log, hit, wood, 90.0);
        let SolidCut::Wedge { depth, .. } = across.cut else {
            panic!("{wood} at 90 deg must wedge, got {:?}", across.cut);
        };
        assert!(depth_band.contains(&depth), "{wood} 90 deg depth {depth}");
        let along = gs4_blow(&log, hit, wood, 0.0);
        let SolidCut::Plane {
            surface: FaceSurface::Split,
            extent: Some(PlaneExtent { half_along, .. }),
            ..
        } = along.cut
        else {
            panic!("{wood} at 0 deg must split, got {:?}", along.cut);
        };
        assert!(
            half_band.contains(&half_along),
            "{wood} 0 deg half-reach {half_along}"
        );
        println!("{wood}: 90 deg depth {depth:.4} m, 0 deg half-reach {half_along:.4} m");
    }
}

#[path = "rotary_tests.rs"]
mod rotary_tests;
