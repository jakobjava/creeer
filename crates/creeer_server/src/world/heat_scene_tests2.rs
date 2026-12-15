//! Fix-round-1 tests for the step-8 heat scene (R2 estimator
//! synthetics, R4 hash sensitivity, R3 clamp cool/open ticks;
//! red-first on 81c26502 — the estimator, pool-mass fields and
//! cool/open constants did not exist there).

use super::clamp::{COOL_STEPS, OPEN_STEPS, SEAL_STEPS, VENT_STEPS};
use super::{ClampOutcome, ForgeOutcome, SceneReport, run, tick_gates_pass};

// --- Fix round 1: unified estimator (R2), hash sensitivity (R4) ---

#[test]
fn tick_gate_estimator_synthetic_vectors() {
    // R2 synthetic vectors (red on 81c26502: no estimator existed):
    // sustained cost over either gate fails; one preemption spike in
    // an otherwise clean run passes; too few samples never passes.
    let sustained_6ms: Vec<f64> = vec![6.0; 1200];
    assert!(
        !tick_gates_pass(&sustained_6ms, 600),
        "sustained 6 ms ticks must fail the worst-tick gate"
    );
    let mut one_spike = vec![0.1; 1200];
    one_spike[700] = 62.0;
    assert!(
        tick_gates_pass(&one_spike, 600),
        "one spike amid clean ticks must pass (raw worst still reported)"
    );
    let sustained_3ms: Vec<f64> = vec![3.0; 1200];
    assert!(
        !tick_gates_pass(&sustained_3ms, 600),
        "sustained 3 ms ticks must fail the p99 gate inside every window"
    );
    assert!(
        !tick_gates_pass(&vec![0.1; 100], 600),
        "fewer samples than the window must fail (no vacuous pass)"
    );
}

/// One report with fixed outcomes except the fields under test.
fn report(pool_at_min: f64, pool_final: f64, clamp_ticks: usize) -> SceneReport {
    SceneReport {
        forge: ForgeOutcome {
            peak_bed_c: 1113.0,
            final_bed_c: 975.0,
            final_charge_k: 1263.0,
            min_fraction_solid: 0.0,
            final_fraction_solid: 0.062,
            pool_mass_at_min_kg: pool_at_min,
            final_pool_mass_kg: pool_final,
            mean_l_min: 285.0,
            peak_bed_any_c: 1135.0,
        },
        clamp: ClampOutcome {
            char_kg: 4.868,
            virgin_kg: 0.0,
            ash_kg: 0.144,
            peak_bed_c: 755.0,
            dry_kg: 18.0,
            wet_kg: 20.7,
            final_bed_c: 0.0,
        },
        tick_ms: Vec::new(),
        forge_ticks: 36000,
        clamp_ticks,
    }
}

#[test]
fn outcome_hash_sensitive_to_pool_mass_and_clamp_ticks() {
    // R4 (red on 81c26502: hash mixed neither pool mass nor clamp ticks).
    let base = report(0.3, 0.3, 32400);
    assert_ne!(
        base.outcome_hash(),
        report(0.29, 0.3, 32400).outcome_hash(),
        "pool mass at minimum fraction must move the hash"
    );
    assert_ne!(
        base.outcome_hash(),
        report(0.3, 0.31, 32400).outcome_hash(),
        "final pool mass must move the hash"
    );
    assert_ne!(
        base.outcome_hash(),
        report(0.3, 0.3, 32401).outcome_hash(),
        "clamp tick count must move the hash"
    );
}

#[test]
fn clamp_ticks_include_cool_and_open_segments() {
    // R3 (red on 81c26502: cool/open stepped zero ticks).

    let r = run();
    assert_eq!(
        r.clamp_ticks,
        VENT_STEPS + SEAL_STEPS + COOL_STEPS + OPEN_STEPS,
        "clamp ticks must count vent+seal+cool+open (got {})",
        r.clamp_ticks
    );
    assert!(
        r.clamp_ticks > VENT_STEPS + SEAL_STEPS,
        "cool/open segments must step ticks, not just rebuild"
    );
    println!(
        "clamp after cool/open: char {:.3} kg (scaled {:.1}/200 kg), final bed {:.0} C",
        r.clamp.char_kg,
        r.char_per_200kg_airdry(),
        r.clamp.final_bed_c
    );
}
