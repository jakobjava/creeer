//! Live-hook hosted tests, part 4: hand-pump routing through the
//! reservoir and the forge melt acceptance (split from part 2 for
//! the 400-line gate). Pumping is grab/hold only (Law 6); no test
//! states an airflow.

use super::super::heat_live_enclosure::HeatDefaults;
use super::heat_live_tests::{
    Forge, PUMP_NOZZLE_SIZE, RES_NOZZLE_SIZE, box_solid, build_bellows, build_hearth, clamp_body,
    forge_of, frame0, settle, stage_forge,
};
use super::heat_live_tests2::pump_for;
use super::item_bodies::body_of;
use super::tests::world;
use super::tests3::stage_clamp_pile;
use super::*;
use creeer_net::message::Command;
use creeer_sim::items::{Form, Item, Piece};
use std::time::Instant;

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

/// R-B2: a nozzle hovering inside the old bounding-sphere radii sum
/// but touching nothing routes nothing (contact, not proximity).
#[test]
fn a_hovering_nozzle_routes_nothing() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    let inz = w.index(f.nozzle).unwrap();
    w.world.bodies[inz].structure.position[0] += f.up * 0.18;
    w.world.bodies[inz]
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    settle(&mut w, f.ada, 30);
    assert!(
        !w.bodies_contact(f.nozzle, f.bed),
        "hovering nozzle touches no bed"
    );
    let routed0 = w.chambers[0].routed_mol;
    let books = pump_for(&mut w, &f, super::heat_live_tests::CYCLE_S * 4.0);
    println!(
        "hover nozzle: routed {:.4} mol vented {:.3} nozzle {:.3}",
        books.routed_mol, books.vented_mol, books.nozzle_out_mol
    );
    assert!(books.nozzle_out_mol > 0.01, "the chamber pumped");
    assert_eq!(
        books.routed_mol, routed0,
        "hovering nozzle routed nothing since the lift"
    );
    assert!(books.vented_mol > 0.01, "flow vented instead");
}

/// R-B2: a hovering second bag (sphere-overlapping both boards,
/// touching neither) never binds; formation needs real contact.
#[test]
fn a_hovering_bag_never_binds() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    assert!(w.chambers.iter().any(|a| a.formed), "staged bellows formed");
    let ibag = w.index(f.bag).unwrap();
    w.world.bodies[ibag].structure.position[0] += f.north * 1.5;
    settle(&mut w, f.ada, 2);
    assert!(
        w.chambers.iter().all(|a| !a.formed),
        "real bag away: unformed"
    );
    let mut hover_piece = Piece::solid(
        "leather",
        900.0,
        Form::Block {
            size: super::heat_live_tests::BAG_SIZE,
        },
    );
    hover_piece.wall = super::heat_live_tests::BAG_WALL;
    let hover_item = Item::Piece(hover_piece, vec![]);
    let mut hover_body = body_of(
        &hover_item,
        f.hinge - f.east * 0.15 + f.up * 0.05,
        w.items.densities.as_ref(),
    );
    hover_body.structure.orientation[0] = f.frame;
    let hover = w.add_unlifted(hover_body);
    w.items.bodies.insert(hover, hover_item);
    settle(&mut w, f.ada, 30);
    assert!(
        w.chambers.iter().all(|a| !a.formed),
        "hovering bag (no contact) must not form a chamber"
    );
}

/// R-B2: removing nozzle-bed contact mid-run stops routing at the
/// next hot call (no transferred-window leakage).
#[test]
fn removing_nozzle_contact_stops_routing() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    let first = pump_for(&mut w, &f, super::heat_live_tests::CYCLE_S * 4.0);
    assert!(
        first.routed_mol > 0.01,
        "joined nozzle routed: {}",
        first.routed_mol
    );
    w.apply(&Command::Drop, Some(f.ada))
        .expect("let go of the board");
    let inz = w.index(f.nozzle).unwrap();
    w.world.bodies[inz].structure.position[0] += f.up * 0.18;
    w.world.bodies[inz]
        .structure
        .set_support(0, creeer_physics::structure::Support::Clamped);
    let second = pump_for(&mut w, &f, super::heat_live_tests::CYCLE_S * 4.0);
    println!(
        "contact removed: routed before {:.3} after {:.3} vented {:.3}",
        first.routed_mol, second.routed_mol, second.vented_mol
    );
    assert_eq!(
        second.routed_mol, first.routed_mol,
        "no routing after contact removal"
    );
    assert!(
        second.vented_mol > 0.01,
        "flow vented after contact removal"
    );
}

/// R-M5: backflow windows book explicitly — delivered (gross,
/// applied at the site) minus backflow-from-site equals the
/// consumed signed book, and vented stays the unjoined book.
#[test]
fn backflow_windows_book_delivered_minus_backflow() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    let books = pump_for(&mut w, &f, super::heat_live_tests::CYCLE_S * 6.0);
    println!(
        "direct: delivered {:.3} backflow {:.3} vented {:.3} consumed {:.3} nozzle {:.3}",
        books.routed_mol,
        books.backflow_mol,
        books.vented_mol,
        books.last_routed_out_mol,
        books.nozzle_out_mol
    );
    assert!(
        books.backflow_mol > 0.01,
        "intake backflow windows occurred: {}",
        books.backflow_mol
    );
    assert!(books.routed_mol > 0.01, "delivered gross positive windows");
    let net = books.routed_mol - books.backflow_mol + books.vented_mol;
    assert!(
        (net - books.last_routed_out_mol).abs() <= 1e-9 * books.last_routed_out_mol.abs().max(1.0),
        "delivered - backflow + vented {net} == consumed {}",
        books.last_routed_out_mol
    );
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
/// Pump bellows feeding a weighted reservoir bellows feeding the hearth.
pub(super) fn stage_forge_reservoir() -> (ServerWorld, Forge) {
    stage_forge_reservoir_sized(RES_NOZZLE_SIZE)
}

pub(super) fn stage_forge_reservoir_sized(res_nozzle_size: DVec3) -> (ServerWorld, Forge) {
    let mut w = world();
    let f0 = frame0(&mut w);
    let feet = w.ground_under(f0.centre + f0.east * 1.9);
    let (slab, crucible, bed, slab_top) = build_hearth(&mut w, &f0, feet);
    let hinge_res = slab_top + f0.east * 0.05 + f0.up * 0.39;
    let res_nozzle_at = slab_top + f0.east * 0.07 + f0.up * (res_nozzle_size.y / 2.0);
    let (res_lower, res_upper, res_bag, res_nozzle) =
        build_bellows(&mut w, &f0, hinge_res, res_nozzle_size, res_nozzle_at);
    let _ = res_lower;
    let _ = res_bag;
    // Stone weighting the reservoir board at its centre station.
    let stone_c = hinge_res + f0.x_dir * (BOARD_L / 2.0) + f0.up * (BOARD_THICK + 0.055 - 0.002);
    let stone = box_solid(
        &mut w,
        DVec3::new(0.14, 0.055, 0.14),
        "oak_green",
        f0.oak_density,
        stone_c,
        f0.frame,
    );
    clamp_body(&mut w, stone); // lashed weight: stays on the board
    let hinge_pump = hinge_res + f0.x_dir * 0.78;
    let pump_nozzle_at = hinge_pump - f0.x_dir * 0.28;
    let (lower, upper, bag, nozzle) =
        build_bellows(&mut w, &f0, hinge_pump, PUMP_NOZZLE_SIZE, pump_nozzle_at);
    // Leather inlet flap at the pump/reservoir junction (clamped).
    let flap_piece = Piece::solid(
        "leather",
        900.0,
        Form::Block {
            size: DVec3::new(0.08, 0.004, 0.08),
        },
    );
    let flap_item = Item::Piece(flap_piece, vec![]);
    let mut flap_body = body_of(
        &flap_item,
        hinge_pump - f0.x_dir * 0.56 + f0.up * 0.005,
        w.items.densities.as_ref(),
    );
    flap_body.structure.orientation[0] = f0.frame;
    let flap = w.add_unlifted(flap_body);
    clamp_body(&mut w, flap);
    w.items.bodies.insert(flap, flap_item);
    settle(&mut w, f0.ada, 120);
    let mut f = forge_of(
        &f0, slab, crucible, bed, lower, upper, bag, nozzle, hinge_pump,
    );
    f.res_upper = Some(res_upper);
    f.res_nozzle = Some(res_nozzle);
    f.stone = Some(stone);
    f.flap = Some(flap);
    (w, f)
}
