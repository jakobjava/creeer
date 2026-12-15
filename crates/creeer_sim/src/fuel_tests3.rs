//! Step-4 review minor 2 (step-3 review item 6 follow-up): the yield
//! telescoping invariant must also charge peak rises that arrive through
//! the bath *after conversion completes*. Pre-fix, the pyrolysis sub-step
//! recorded the new peak unconditionally (`peak_k = max(peak, t1)`) and
//! charged the rise only inside its `delta > 0` branch, so once the virgin
//! was gone a bath ramp raised `peak_k` silently and the remaining char
//! was never reclassified: char stayed above `converted * y(peak)`.

use crate::fuel::FuelEnvironment;
use crate::fuel_tests::{Totals, lump, mat};
use crate::heat_state::SolidHeat;

const AMBIENT: f64 = 293.15;
const BATH_500C: f64 = 500.0 + 273.15;

#[test]
fn bath_ramp_after_full_conversion_still_charges_the_secondary_loss() {
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let mut lump = lump(1.0, &SolidHeat::uniform(AMBIENT), &material);
    let h_initial = lump.sensible_joules();
    let mut totals = Totals::default();

    // Phase 1: pyrolyse fully in the 500 C inert bath (the oven rig).
    let env1 = FuelEnvironment::inert_bath(BATH_500C, 30.0);
    for _ in 0..20_000 {
        totals.add(&lump.step(&reaction, &env1, 0.1));
        if lump.virgin_kg() < 1e-3 {
            break;
        }
    }
    assert!(lump.virgin_kg() < 1e-3, "phase 1 pyrolysed fully");
    let char1 = lump.char_kg();
    let peak1 = lump.peak_k();
    let converted = 1.0 - lump.virgin_kg();
    println!(
        "minor2 phase1: char {char1:.6} vs converted*y(peak) {:.6} (virgin left {:.2e})",
        converted * reaction.yield_at(peak1),
        lump.virgin_kg()
    );

    // Phase 2: inert bath ramp to 900 C. No virgin left to pyrolyse, no
    // oxygen to oxidise: the only way char can move is the secondary
    // loss on the rising peak (yield table falls with peak temperature).
    let env2 = FuelEnvironment::inert_bath(900.0 + 273.15, 30.0);
    let h_phase2_start = lump.sensible_joules();
    let mut totals2 = Totals::default();
    for _ in 0..6000 {
        totals2.add(&lump.step(&reaction, &env2, 0.1));
    }
    let char2 = lump.char_kg();
    let peak2 = lump.peak_k();
    // Converted at phase-2 end: the last <1e-3 kg of virgin left at the
    // phase-1 break pyrolyses during the ramp and counts here.
    let expect2 = (1.0 - lump.virgin_kg()) * reaction.yield_at(peak2);
    let loss = char1 - char2;
    println!(
        "minor2: phase1 char {char1:.4} at peak {peak1:.0} K; phase2 bath 900 C: \
         peak {peak2:.0} K, char {char2:.4} vs converted*y(peak) {expect2:.4}, \
         secondary loss in phase 2 {loss:.4} kg"
    );
    assert!(
        loss > 0.01,
        "bath ramp after conversion must charge a secondary loss > 0.01 kg (got {loss:.4})"
    );
    let rel = (char2 - expect2).abs() / expect2;
    assert!(
        rel <= 1e-6,
        "char after ramp {char2:.4} vs converted*y(peak {peak2:.0} K) {expect2:.4} (rel {rel:e})"
    );
    let imbalance2 = totals2.energy_imbalance(&lump, h_phase2_start);
    assert!(imbalance2 <= 1e-9, "phase-2 energy ledger {imbalance2:e}");
    let _ = h_initial;
}
