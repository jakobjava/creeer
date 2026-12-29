//! End-to-end physical G3.2 forge loop integration tests:
//! 1. Cold raw matter -> flint-and-steel `Command::Strike` spark deposit +
//!    `take_sparks()` event -> ignition past `SLEEP_K` -> live burning `HotSite`.
//! 2. Player-hinged built-board bellows (`Command::Fasten(..., "bast_hinge")`,
//!    leather bag, hollow clay nozzle through the hearth tuyere gap) -> live
//!    chamber formation -> hand-pumped airflow boosting bed & crucible
//!    temperatures above natural draft and melting the metal charge.
//! 3. (`forge_e2e_tests2.rs`) Molten bronze pour into hollow bar mould ->
//!    solidified `SolidBody` with conserved mass and synthesized alloy
//!    `MatterLaw` + `advance_sleep` overnight burn check.

use super::hot_site::SLEEP_K;
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::{AvatarInput, Command, Target};
use tests2::{
    AMBIENT_K, bronze_bulk, bulk_of, frame_quat, load_crucible, set_pose,
    settle_player, staged_forge,
};

#[test]
fn forge_e2e_spark_strike_emits_events_deposits_heat_and_wakes_hearth() {
    let (mut w, site, ada) = staged_forge();
    assert!(
        w.hot.entries.iter().all(|e| e.site.sleeping()),
        "starts with nothing burning"
    );
    assert!(w.chambers.is_empty(), "starts with zero chambers");
    let bed0 = bulk_of(&w, site.charcoal_bed);
    assert!((bed0.temperature - AMBIENT_K).abs() < 1e-6);

    let chg0 = bronze_bulk(&w, 0.05, AMBIENT_K);
    load_crucible(&mut w, site.crucible, chg0);
    let q = frame_quat(site.east, site.up(), site.north);
    set_pose(&mut w, site.crucible, site.at(-0.14, 0.085, 0.14), q);
    let tinder_pos = w.pose(site.tinder).expect("tinder pose").0;
    let flint_hold = tinder_pos - site.north * 0.09 + site.up() * 0.03;
    set_pose(&mut w, site.flint_cobble, flint_hold, q);
    settle_player(&mut w, ada, 20);
    // Check true local offsets of tinder vs charcoal bed after settle.
    let tinder_pos = w.pose(site.tinder).expect("tinder pose").0;
    // Check tinder touches charcoal bed after settle.
    let bed_pos = w.pose(site.charcoal_bed).expect("bed pose").0;
    let ti = w.index(site.tinder).expect("tinder body");
    let bi = w.index(site.charcoal_bed).expect("bed body");
    let gap_m = (tinder_pos - bed_pos).length();
    assert!(
        w.world
            .touches_body(ti, bi, w.heat_live.defaults.contact_margin_m),
        "char_cloth tinder must touch charcoal bed (gap {gap_m:.3} m)"
    );

    let striker_pos = w.pose(site.striker).expect("striker pose").0;
    w.apply(
        &Command::Grab(Target {
            body: Some(site.striker),
            at: striker_pos,
            seen: w.tick as f64,
        }),
        Some(ada),
    )
    .expect("grab raw steel striker");
    assert_eq!(w.carried(ada), Some(site.striker));

    let _ = w.take_sparks();
    let bed_before = bulk_of(&w, site.charcoal_bed).temperature;
    let tinder_before = w.solids.bodies[&site.tinder].heat.surface_k;
    let mut total_spark_j = 0.0_f64;
    let mut spark_events = 0usize;
    let mut strikes_used = 0u32;
    for s in 1..=5 {
        // Hold the chert steady beside the char_cloth between blows (as the off-hand does).
        set_pose(&mut w, site.flint_cobble, flint_hold, q);
        let mut issued = false;
        for _ in 0..180 {
            let cobble_pos = w.pose(site.flint_cobble).expect("cobble pose").0;
            if w.apply(
                &Command::Strike {
                    target: Target {
                        body: Some(site.flint_cobble),
                        at: cobble_pos,
                        seen: w.tick as f64,
                    },
                    started: w.tick as f64,
                },
                Some(ada),
            )
            .is_ok()
            {
                issued = true;
                break;
            }
            w.steer(ada, &AvatarInput::default());
            w.step();
        }
        assert!(issued, "player could start strike {s}");
        strikes_used = s;
        for _ in 0..180 {
            w.steer(ada, &AvatarInput::default());
            w.step();
            let batch = w.take_sparks();
            if !batch.is_empty() {
                spark_events += batch.len();
                total_spark_j += batch.iter().map(|ev| ev.energy_j).sum::<f64>();
                break;
            }
        }
        if let Some(st) = w.embers.get(&site.tinder) {
            eprintln!(
                "  strike {s}: spot_j={:.4} J caught={}",
                st.spot_j, st.caught
            );
            if st.caught {
                break;
            }
        }
    }
    let bed_after = bulk_of(&w, site.charcoal_bed).temperature;
    let tinder_after = w.solids.bodies[&site.tinder].heat.surface_k;
    let char_row = w
        .items
        .densities
        .as_ref()
        .unwrap()
        .material("charcoal_wood")
        .unwrap();
    let bed_gained_j = bed0.mass * char_row.specific_heat.at(bed_before) * (bed_after - bed_before);
    let tinder_caught = w.embers.get(&site.tinder).is_some_and(|e| e.caught);
    eprintln!(
        "Test 1 real Command::Strike x{strikes_used}: spark_events={spark_events} total_spark_j={total_spark_j:.4} J | tinder {tinder_before:.4}->{tinder_after:.4} K (caught={tinder_caught}) | bed {bed_before:.4}->{bed_after:.4} K (+{bed_gained_j:.4} J)",
    );
    assert!(spark_events > 0, "steel-on-chert emits spark events");
    assert!(total_spark_j > 0.0 && total_spark_j.is_finite());
    assert!(
        tinder_caught,
        "char_cloth tinder caught a glowing ember in <= 5 real strikes (used {strikes_used})"
    );
    assert!(
        tinder_after > tinder_before || bed_after > bed_before,
        "sparks deposited real heat"
    );

    // Let the real glowing char_cloth ember smoulder (10 Hz) and transfer heat
    // into the touching 0.50 kg charcoal bed via radiation + conduction.
    let ember_m0 = w.solids.bodies[&site.tinder].mass();
    let mut ember_peak_k = tinder_after;
    for _ in 0..4000 {
        w.step_glowing_embers(0.1);
        w.transfer_contact_ignition(0.1);
        // (As the world does each tenth of a second: the fire crosses the heap, ADR-0127.)
        w.hot_sites_step(0.1);
        if let Some(s) = w.solids.bodies.get(&site.tinder) {
            ember_peak_k = ember_peak_k.max(s.heat.surface_k);
        }
        if bulk_of(&w, site.charcoal_bed).temperature >= 750.0 {
            break;
        }
    }
    let ember_m1 = w.solids.bodies[&site.tinder].mass();
    let bed_lit_k = bulk_of(&w, site.charcoal_bed).temperature;
    eprintln!(
        "Test 1 after char_cloth ember burn: ember_peak={ember_peak_k:.1} K ember_mass {ember_m0:.5}->{ember_m1:.5} kg | bed_T={bed_lit_k:.2} K (sites={})",
        w.hot.entries.len()
    );
    assert!(ember_peak_k > 622.15, "char_cloth glowed past 349 °C");
    assert!(ember_m1 < ember_m0, "ember consumed real carbon mass");
    assert!(
        bed_lit_k > 723.15,
        "charcoal past ignition from real char_cloth ember: {bed_lit_k:.2} K"
    );
    w.hot_sites_step(0.1);
    let entry = w
        .hot
        .entries
        .iter_mut()
        .find(|e| e.bed == site.charcoal_bed)
        .expect("live HotSite woke from sparked charcoal bed");
    let t_wake = entry.site.bed_temperature_k();
    assert!(t_wake >= SLEEP_K, "HotSite woke burning: {t_wake:.2} K");
    let m_before = entry.site.bed_mass_kg();
    entry.site.set_airflow_m3_s(300.0 * 1e-3 / 60.0);
    let mut peak_bed_k = t_wake;
    for _ in 0..1200 {
        w.step();
        if let Some(e) = w.hot.entries.iter().find(|e| e.bed == site.charcoal_bed) {
            peak_bed_k = peak_bed_k.max(e.site.bed_temperature_k());
        }
    }
    let entry = w
        .hot
        .entries
        .iter()
        .find(|e| e.bed == site.charcoal_bed)
        .unwrap();
    eprintln!(
        "Test 1 sustained burn (20s): bed_T {t_wake:.1}->{:.1} K (peak {peak_bed_k:.1} K) | bed_mass {m_before:.4}->{:.4} kg",
        entry.site.bed_temperature_k(),
        entry.site.bed_mass_kg()
    );
    assert!(peak_bed_k >= t_wake && entry.site.bed_temperature_k() >= SLEEP_K);
    assert!(entry.site.bed_mass_kg() < m_before);
}

#[cfg(test)]
#[path = "forge_e2e_tests4.rs"]
mod tests4;

#[cfg(test)]
#[path = "forge_e2e_tests2.rs"]
mod tests2;

#[cfg(test)]
#[path = "forge_e2e_tests3.rs"]
mod tests3;

#[cfg(test)]
#[path = "forge_play_tests.rs"]
mod forge_play_tests;
