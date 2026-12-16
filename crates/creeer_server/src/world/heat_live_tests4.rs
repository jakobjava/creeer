//! Live-hook hosted tests, part 4: hand-pump routing through the
//! reservoir and the forge melt acceptance (split from part 2 for
//! the 400-line gate). Pumping is grab/hold only (Law 6); no test
//! states an airflow.

use super::heat_live::HeatDefaults;
use super::heat_live_tests::{settle, stage_forge_reservoir};
use super::heat_live_tests2::pump_for;

/// R-M8: every heat-live modelling literal lives in the data row;
/// the shipped file parses to the round-0 values, and broken rows
/// refuse loudly (never a silent default).
#[test]
fn heat_defaults_live_in_data_and_refuse_when_broken() {
    let shipped = HeatDefaults::from_data(&creeer_data::Data::base()).expect("shipped heat row");
    assert_eq!(shipped.cover_thickness_m, 0.15);
    assert_eq!(shipped.cover_conductivity_w_per_m_k, 0.6);
    assert_eq!(shipped.support_slack_m, 0.09);
    assert_eq!(shipped.cover_reach_m, 2.0);
    assert!(shipped.contact_margin_m > 0.0 && shipped.contact_margin_m < 0.01);
    // Missing field refuses.
    assert!(HeatDefaults::parse("[(cover_thickness_m: 0.15)]").is_err());
    // Negative reach refuses.
    let bad = "[(cover_thickness_m: 0.15, cover_conductivity_w_per_m_k: 0.6, support_slack_m: 0.09, cover_reach_m: -1.0, contact_margin_m: 0.002)]";
    assert!(HeatDefaults::parse(bad).is_err(), "negative reach refused");
    // Empty list refuses (no silent default).
    assert!(HeatDefaults::parse("[]").is_err());
}

/// Hand-pump routing through the reservoir (brief tests 2+4):
/// pump moles transfer into the weighted reservoir, whose steady
/// outflow routes into the joined site (ledger exact), and the
/// bed peaks in the step-3 band.
#[test]
fn hand_pumping_through_the_reservoir_routes_to_the_forge_band() {
    let (mut w, f) = stage_forge_reservoir();
    settle(&mut w, f.ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "the seated hearth forms its site");
    assert_eq!(
        w.chambers.iter().filter(|a| a.formed).count(),
        2,
        "pump + reservoir formed"
    );
    let books = pump_for(&mut w, &f, 240.0);
    let mean_l_min =
        books.routed_mol * creeer_materials::species::R * 293.15 / 101_325.0 * 1e3 / 240.0 * 60.0;
    let res = w
        .chambers
        .iter()
        .find(|a| a.free_board == f.res_upper.unwrap())
        .expect("reservoir assembly");
    println!(
        "reservoir pump 240s: peak bed {:.0} C@{:.0}s, routed {:.3} mol ({mean_l_min:.0} L/min mean, peakwin {:.0}), vented {:.2e}, pump nozzle {:.3} transfer {:.3} flapheld {:.3}, minfrac {:.3} melt@{:.0}s res[drive {:.3} m pressure {:.0} Pa moles {:.2} load {:.1} kg flap {:?}]",
        books.peak_bed_c,
        books.peak_bed_s,
        books.routed_mol,
        books.max_qwin_l_min,
        books.vented_mol,
        books.nozzle_out_mol,
        books.transfer_in_mol,
        books.flap_held_mol,
        books.min_fraction_solid,
        books.melt_s,
        res.chamber.drive_m(),
        res.chamber.pressure_pa(),
        res.chamber.moles(),
        res.load_mass_kg,
        w.chambers
            .iter()
            .find(|a| a.free_board == f.upper)
            .and_then(|a| a.flap)
    );
    let total = books.routed_mol + books.vented_mol;
    assert!(
        (total - books.last_routed_out_mol).abs()
            <= 1e-9 * books.last_routed_out_mol.abs().max(1.0),
        "routed ledger closes: {total} vs consumed {}",
        books.last_routed_out_mol
    );
    assert!(
        (books.transfer_in_mol - books.flap_held_mol - books.nozzle_out_mol).abs()
            <= 1e-9 * books.nozzle_out_mol.abs().max(1.0),
        "transfer ledger closes: reservoir in {} minus flap-held {} vs pump net out {}",
        books.transfer_in_mol,
        books.flap_held_mol,
        books.nozzle_out_mol
    );
    assert!(
        books.vented_mol.abs() < 1e-9,
        "nothing vented (got {})",
        books.vented_mol
    );
    assert!(
        books.routed_mol <= books.transfer_in_mol + 0.1,
        "no minted air: routed {} vs transferred {}",
        books.routed_mol,
        books.transfer_in_mol
    );
    assert!(
        (1050.0..=1350.0).contains(&books.peak_bed_c),
        "bed peaked at {:.0} C, outside the step-3 band [1050, 1350]",
        books.peak_bed_c
    );
    assert!(
        books.max_theta_actual < 0.35,
        "board tracked the plan, no flap runaway (max {:.3} rad vs plan 0.22)",
        books.max_theta_actual
    );
    assert_eq!(
        w.hot.entries[0].site.airflow_m3_s(),
        0.0,
        "the persisted airflow stays the unjoined default"
    );
}

/// Forge acceptance (brief test 4, the headline): player-built
/// hearth + bellows + reservoir + crucible charge, hand-pumped
/// only, reaches melt in the hosted world.
#[test]
fn a_hand_pumped_forge_melts_its_crucible_charge() {
    let (mut w, f) = stage_forge_reservoir();
    settle(&mut w, f.ada, 30);
    let books = pump_for(&mut w, &f, 240.0);
    let charge = w.hot.entries[0].site.charge_bulk();
    println!(
        "forge: peak bed {:.0} C@{:.0}s, min solid fraction {:.3} melt@{:.0}s, charge now {:.0} K frac {:.3}",
        books.peak_bed_c,
        books.peak_bed_s,
        books.min_fraction_solid,
        books.melt_s,
        charge.temperature,
        charge.phase_fraction_solid
    );
    assert!(
        books.min_fraction_solid < 1.0,
        "charge reached melt (liquid fraction > 0): min solid fraction {}",
        books.min_fraction_solid
    );
    assert!(
        books.peak_bed_c >= 1050.0,
        "bed reached the liquidus band (peak {:.0} C)",
        books.peak_bed_c
    );
}
