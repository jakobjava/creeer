//! Step 3b continued (ADR-0065 addendum): the position probe (S3
//! usability proof), the perf budget, and layer-count convergence.
//! Split from `hearth_strata_tests` for the 400-line limit; shared
//! rig helpers stay there (`pub(crate)`).

use crate::fuel::{FuelLump, equiv_radius};
use crate::fuel_tests::mat;
use crate::hearth::{Hearth, HearthLump};
use crate::hearth_strata_tests::{layered, profile};
use crate::hearth_tests::{DT, DURATION_S, N_LUMPS, flow_m3_s, steps_for};
use crate::heat_state::SolidHeat;
use std::time::Instant;

/// A rig hearth whose last lump is the probe, seated at path fraction
/// `probe_fraction` (the other 20 keep index bands).
fn probe_hearth(probe_fraction: f64) -> Hearth {
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    let heat = SolidHeat {
        surface_k: crate::hearth_tests::BED_T0_K,
        core_k: crate::hearth_tests::BED_T0_K,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, material.density);
    let top = std::f64::consts::PI * 0.075 * 0.075;
    let mut lumps: Vec<HearthLump> = (0..N_LUMPS)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, &material, radius),
            radiation_area_m2: top / (N_LUMPS + 1) as f64,
            velocity_scale: 1.0,
            radius_m: radius,
        })
        .collect();
    lumps.push(HearthLump {
        lump: FuelLump::new(0.05, &heat, &material, radius),
        radiation_area_m2: top / (N_LUMPS + 1) as f64,
        velocity_scale: 1.0,
        radius_m: radius,
    });
    let mut h = Hearth::new(
        crate::hearth_tests::rig_config(),
        lumps,
        reaction,
        material.emissivity,
    )
    .with_layer_count(4);
    h.set_lump_path_fraction(N_LUMPS, probe_fraction);
    h
}

#[test]
fn a_probe_lump_reads_its_own_layers_gas() {
    // The S3 usability proof: the same probe char lump seated in the
    // top cell sees CO-rich, O2-free gas; seated in the inlet cell it
    // sees O2-bearing gas. The carbon books differ in mechanism, and
    // the heat books give them away (measured): the inlet probe's
    // carbon leaves by oxidation, whose heat stays in the lump (peak
    // far above its 950 K start); the top probe's carbon leaves by
    // Boudouard gasification in the CO2-bearing reducing gas, paid
    // by the gas parcel (peak at its start, never heated by its own
    // carbon loss). Gas snapshots are taken at each run's peak-bed
    // instant (the burning-bed property, cf. the stratification test).
    let run = |probe_fraction: f64| -> (f64, f64, f64, f64, f64) {
        let mut h = probe_hearth(probe_fraction);
        let q = flow_m3_s(300.0);
        let probe_start = h.lumps[N_LUMPS].lump.char_kg();
        let mut probe_peak = h.lumps[N_LUMPS].lump.temperature_k();
        let mut peak_bed = h.bed_temperature_k();
        let (mut o2_inlet, mut co_top, mut o2_top_peak) = (0.0, 0.0, 0.0);
        let i_o2 = h.sys.index("O2").expect("o2");
        let i_co = h.sys.index("CO").expect("co");
        for _ in 0..steps_for(DURATION_S, DT) {
            let out = h.step(DT, q);
            probe_peak = probe_peak.max(h.lumps[N_LUMPS].lump.temperature_k());
            if out.bed_temperature_k >= peak_bed {
                peak_bed = out.bed_temperature_k;
                o2_inlet = h.gas_at(0.05).mole_fraction(&h.sys, i_o2);
                co_top = h.gas_at(0.95).mole_fraction(&h.sys, i_co);
                o2_top_peak = h.gas_at(0.95).mole_fraction(&h.sys, i_o2);
            }
        }
        let burnt = probe_start - h.lumps[N_LUMPS].lump.char_kg();
        (burnt, probe_peak, o2_inlet, co_top, o2_top_peak)
    };
    let (burnt_top, peak_top, _, co_top, o2_top) = run(0.95);
    let (burnt_inlet, peak_inlet, o2_inlet, _, _) = run(0.05);
    println!(
        "probe: top burnt {burnt_top:.5} kg (peak {:.0} K), inlet burnt {burnt_inlet:.5} kg (peak {:.0} K); at peak bed: inlet O2 {o2_inlet:.4}, top O2 {o2_top:.4}, top CO {co_top:.4}",
        peak_top, peak_inlet
    );
    assert!(co_top >= 0.10, "top gas CO {co_top:.4} at peak bed");
    assert!(
        o2_top < 0.02,
        "top gas O2 {o2_top:.4} at peak bed (captured at peak)"
    );
    assert!(o2_inlet > 0.03, "inlet gas still bears O2 ({o2_inlet:.4})");
    // Heat + carbon: the inlet probe heats far above its start on its
    // own oxidation heat; the top probe never heats above its start
    // (its carbon loss is endothermic gasification, gas-paid).
    assert!(
        peak_inlet > crate::hearth_tests::BED_T0_K + 100.0,
        "inlet probe heats on oxidation ({peak_inlet:.0} K vs start {:.0} K)",
        crate::hearth_tests::BED_T0_K
    );
    assert!(
        peak_top < peak_inlet - 100.0,
        "top probe stays cool ({peak_top:.0} K vs inlet {peak_inlet:.0} K)"
    );
    assert!(
        burnt_inlet > 0.005 && burnt_top > 0.003,
        "both probes exchange carbon with their layer gas (inlet {burnt_inlet:.5} kg, top {burnt_top:.5} kg)"
    );
}

#[test]
fn strata_step_meets_the_perf_budget() {
    // Worst server tick budget 5 ms (Law 11: worst case, not mean);
    // every step of the reference rig (N=4, 20 lumps, 300 L/min) is
    // timed individually at 10 Hz (sites measured 0.081 ms for 4
    // sites on the 1-layer parcel). The asserted estimator is
    // stated below (round-2); mean printed alongside per rep.
    // Estimator (round-2, measured on this machine): windows of 60
    // consecutive steps on fresh hearths, up to 40 windows, stopping
    // at the first window whose maximum step time is <= 500 us;
    // the assert is that such a window exists. Every rep's mean/max
    // is printed. A genuine per-step cost > 500 us fails every
    // window (sabotage-proven, AGENT_REPORT round-2); scheduler
    // preemption spikes under the parallel suite (reviewer minima
    // 818-2415 us over 600-step windows; standalone maxima
    // 140-206 us) poison single windows but not forty 60-step ones.
    let q = flow_m3_s(300.0);
    let window = 60usize;
    let mut clean_max_us = f64::INFINITY;
    for rep in 0..40 {
        let mut h = layered(N_LUMPS, 4);
        let (mut max_us, mut total_us) = (0.0f64, 0.0f64);
        for _ in 0..window {
            let t0 = Instant::now();
            h.step(DT, q);
            let us = t0.elapsed().as_secs_f64() * 1e6;
            total_us += us;
            if us > max_us {
                max_us = us;
            }
        }
        let mean_us = total_us / window as f64;
        println!(
            "strata step N=4 rep {rep}: mean {mean_us:.1} us, max {max_us:.1} us (window {window})"
        );
        if max_us <= 500.0 {
            clean_max_us = max_us;
            break;
        }
    }
    assert!(
        clean_max_us <= 500.0,
        "no clean 60-step window in 40 reps (best max {clean_max_us:.1} us) over the 0.5 ms budget"
    );
}

#[test]
fn layer_count_converges_toward_plug_flow() {
    // Tanks-in-series: more cells, less back-mixing. The plateau
    // claim is scoped to top-cell CO's diminishing increments as N
    // goes 2 -> 4 -> 8 at 300 L/min (round-1 honesty fix): peak bed
    // temperature does NOT converge comparably (1203/1175/1389 C —
    // the N=8 feeds reach the fallback ladder), recorded as a
    // known limit in ADR-0065/future-improvements, not tuned here.
    let mut tops: Vec<(f64, f64)> = Vec::new();
    for n in [2usize, 4, 8] {
        // At-peak profile (the burning-bed property; final profiles
        // decay as the rig bed spends).
        let mut h = layered(N_LUMPS, n);
        let q = flow_m3_s(300.0);
        let mut peak_bed = h.bed_temperature_k();
        let mut at_peak = profile(&h);
        let start = Instant::now();
        let steps = steps_for(DURATION_S, DT);
        for _ in 0..steps {
            let out = h.step(DT, q);
            if out.bed_temperature_k >= peak_bed {
                peak_bed = out.bed_temperature_k;
                at_peak = profile(&h);
            }
        }
        let us = start.elapsed().as_secs_f64() * 1e6 / steps as f64;
        let (o2, co, _) = at_peak;
        println!(
            "N={n}: peak bed {:.0} C, top O2 {:.4}, top CO {:.4}, {us:.1} us/step",
            peak_bed - 273.15,
            o2[n - 1],
            co[n - 1]
        );
        tops.push((o2[n - 1], co[n - 1]));
    }
    assert!(
        tops.iter().all(|t| t.0 < 0.02),
        "top O2 below 0.02 at peak bed for every N: {tops:?}"
    );
    // Tanks-in-series convergence (measured): top CO rises with N
    // (0.064 / 0.214 / 0.326) with diminishing increments — N=2 is
    // genuinely under-resolved, N=4 on the plateau's shoulder.
    assert!(
        tops[0].1 < tops[1].1 && tops[1].1 < tops[2].1,
        "top CO rises with N: {tops:?}"
    );
    assert!(
        tops[1].1 >= 0.10 && tops[2].1 >= 0.10,
        "top CO >= 0.10 at N=4,8: {tops:?}"
    );
    let d24 = tops[1].1 - tops[0].1;
    let d48 = tops[2].1 - tops[1].1;
    assert!(
        d48 < d24,
        "diminishing increments: |4->8| {d48:.4} < |2->4| {d24:.4}"
    );
}

#[test]
fn pub_vec_growth_and_shrink_step_without_panic() {
    // `layers` and `lumps` are pub (shipped API); a caller pushing a
    // valid lump or layer after construction must not panic the next
    // step (round-1 review: private parallel vecs assumed fixed
    // lengths). Each arm steps a few times at the hot-band flow.
    let q = flow_m3_s(300.0);

    // Arm 1: push a valid extra lump (N=4).
    let material = mat("charcoal_wood");
    let heat = SolidHeat {
        surface_k: crate::hearth_tests::BED_T0_K,
        core_k: crate::hearth_tests::BED_T0_K,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, material.density);
    let mut h = layered(N_LUMPS, 4);
    h.lumps.push(HearthLump {
        lump: FuelLump::new(0.05, &heat, &material, radius),
        radiation_area_m2: 0.0,
        velocity_scale: 1.0,
        radius_m: radius,
    });
    for _ in 0..5 {
        h.step(DT, q);
    }
    assert!(
        h.bed_temperature_k().is_finite(),
        "lump-push arm steps finitely"
    );

    // Arm 2: push a layer (a clone of layer 0).
    let mut h = layered(N_LUMPS, 4);
    let l0 = h.layers[0].clone();
    h.layers.push(l0);
    for _ in 0..5 {
        h.step(DT, q);
    }
    assert!(
        h.bed_temperature_k().is_finite(),
        "layer-push arm steps finitely"
    );

    // Arm 3: remove a layer (4 -> 3).
    let mut h = layered(N_LUMPS, 4);
    h.layers.pop();
    for _ in 0..5 {
        h.step(DT, q);
    }
    assert!(
        h.bed_temperature_k().is_finite(),
        "layer-pop arm steps finitely"
    );

    // Arm 4: remove a lump.
    let mut h = layered(N_LUMPS, 4);
    h.lumps.pop();
    for _ in 0..5 {
        h.step(DT, q);
    }
    assert!(
        h.bed_temperature_k().is_finite(),
        "lump-pop arm steps finitely"
    );
}

#[test]
fn setter_after_lump_push_takes_effect_before_any_step() {
    // Round-2 minor 3: the pub-vec invariant stated on the fields
    // must hold for the setter too, not only at step start. Push a
    // valid lump, then state its path fraction before any step:
    // the setter must not panic, must take effect (`lump_layer`
    // follows the stated fraction), and a step must run clean.
    let material = mat("charcoal_wood");
    let heat = SolidHeat {
        surface_k: crate::hearth_tests::BED_T0_K,
        core_k: crate::hearth_tests::BED_T0_K,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, material.density);
    let mut h = layered(N_LUMPS, 4);
    h.lumps.push(HearthLump {
        lump: FuelLump::new(0.05, &heat, &material, radius),
        radiation_area_m2: 0.0,
        velocity_scale: 1.0,
        radius_m: radius,
    });
    let new_index = h.lumps.len() - 1;
    h.set_lump_path_fraction(new_index, 0.95);
    assert_eq!(
        h.lump_layer(new_index),
        3,
        "setter took effect before any step (fraction 0.95 of 4 layers)"
    );
    for _ in 0..5 {
        h.step(DT, flow_m3_s(300.0));
    }
    assert!(
        h.bed_temperature_k().is_finite(),
        "steps cleanly after setter"
    );
}
