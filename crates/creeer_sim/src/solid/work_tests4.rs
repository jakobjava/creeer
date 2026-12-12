//! Hand-work calibration for the cog slab (G3.1 phase 2 step 0,
//! ADR-0044 addendum): the shipped woods' sawing/boring specific energies
//! must follow ADR-0048's across-scaling and sit inside the measured bands
//! of `docs/research/tool-work-calibration.md` §5 — gross hand-sawing
//! energy (the contact receives gross stroke work at the handle) and net
//! drilling energy at the bit (a rotary contact receives τ·Δθ).

use creeer_materials::MatterLaw;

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
