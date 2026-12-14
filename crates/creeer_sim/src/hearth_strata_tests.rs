//! Step 3b (ADR-0065 addendum): the stratified parcel — tanks-in-series
//! gas cells along the path on the step-3 charcoal rig (20 x 50 g born-char
//! lumps, lit 950 K, sweep 0/100/300/600/900 L/min). Bands marked
//! "measured" were read off bench runs of this rig, then pinned; the Da
//! derivation behind the revised inlet band is in the ADR addendum.

use crate::hearth::{Hearth, carbon_moles, oxygen_moles};
use crate::hearth_tests::{DT, DURATION_S, N_LUMPS, build_hearth, flow_m3_s, steps_for};
use std::time::Instant;

/// A rig hearth restated with `layers` gas cells along the path.
pub(crate) fn layered(n_lumps: usize, layers: usize) -> Hearth {
    build_hearth(n_lumps).with_layer_count(layers)
}

/// (O2 mole fractions, CO mole fractions, gas temperatures) per layer now.
pub(crate) fn profile(h: &Hearth) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let i_o2 = h.sys.index("O2").expect("o2");
    let i_co = h.sys.index("CO").expect("co");
    let mut o2 = Vec::new();
    let mut co = Vec::new();
    let mut t = Vec::new();
    for layer in &h.layers {
        o2.push(layer.mole_fraction(&h.sys, i_o2));
        co.push(layer.mole_fraction(&h.sys, i_co));
        t.push(layer.temperature_k);
    }
    (o2, co, t)
}

/// Runs a layered rig arm; returns the hearth plus per-layer peak gas
/// temperatures and the peak bed temperature seen.
pub(crate) fn run_layered(
    flow_l_min: f64,
    dt: f64,
    duration_s: f64,
    n_lumps: usize,
    layers: usize,
) -> (Hearth, Vec<f64>, f64, f64) {
    let mut h = layered(n_lumps, layers);
    let q = flow_m3_s(flow_l_min);
    let steps = steps_for(duration_s, dt);
    let mut peak_layer = vec![0.0; layers];
    let mut peak_bed = h.bed_temperature_k();
    let start = Instant::now();
    for _ in 0..steps {
        let out = h.step(dt, q);
        peak_bed = peak_bed.max(out.bed_temperature_k);
        for (p, t) in peak_layer.iter_mut().zip(&out.layer_gas_temperatures_k) {
            if *t > *p {
                *p = *t;
            }
        }
    }
    let us = start.elapsed().as_secs_f64() * 1e6 / steps as f64;
    (h, peak_layer, peak_bed, us)
}

#[test]
fn stratification_at_the_hot_band() {
    // Sustained 300 L/min (the 200-400 hot band's sampled flow): oxygen
    // is consumed along the path while CO is made above the combustion
    // cell and never consumed again. The profile is asserted at the
    // peak-bed instant (by 600 s the rig bed is spent and fresh air
    // passes the inlet cell again — measured inlet O2 back at 0.21;
    // the stratification is a property of the burning bed). Measured
    // bands (bench, this rig): inlet-cell O2 strongly depleted vs the
    // 0.21 inflow but far from zero (Da argument in the ADR), top-cell
    // O2 below 0.02, top-cell CO at or above 0.10, CO non-decreasing.
    let mut h = layered(N_LUMPS, 4);
    let q = flow_m3_s(300.0);
    let mut peak_bed = h.bed_temperature_k();
    let mut at_peak: Option<(Vec<f64>, Vec<f64>, Vec<f64>)> = None;
    for _ in 0..steps_for(DURATION_S, DT) {
        let out = h.step(DT, q);
        if out.bed_temperature_k >= peak_bed {
            peak_bed = out.bed_temperature_k;
            at_peak = Some(profile(&h));
        }
    }
    let (o2, co, t) = at_peak.expect("peak profile");
    let (o2f, cof, _tf) = profile(&h);
    println!(
        "300 L/min N=4: peak bed {:.0} C; at-peak profile (final O2 {:?}, CO {:?}):",
        peak_bed - 273.15,
        o2f.iter()
            .map(|v| (v * 1e4).round() / 1e4)
            .collect::<Vec<_>>(),
        cof.iter()
            .map(|v| (v * 1e4).round() / 1e4)
            .collect::<Vec<_>>()
    );
    for i in 0..o2.len() {
        println!(
            "  layer {i}: gas {:.0} C, O2 {:.4}, CO {:.4}",
            t[i] - 273.15,
            o2[i],
            co[i]
        );
    }
    assert!(
        o2[0] < 0.17,
        "inlet cell depleted vs inflow (measured {:.4})",
        o2[0]
    );
    for w in o2.windows(2) {
        assert!(
            w[1] < w[0],
            "O2 decreases along the path ({:.4} -> {:.4})",
            w[0],
            w[1]
        );
    }
    assert!(o2[3] < 0.02, "top cell O2 {:.4} below 0.02", o2[3]);
    assert!(co[3] >= 0.10, "top cell CO {:.4} at or above 0.10", co[3]);
    for w in co.windows(2) {
        assert!(
            w[1] >= w[0] - 1e-9,
            "CO non-decreasing ({:.4} -> {:.4})",
            w[0],
            w[1]
        );
    }
    // The bed still burns hot underneath the reducing top cell.
    assert!(
        peak_bed - 273.15 >= 1050.0,
        "peak bed {:.0} C stays in the hot band",
        peak_bed - 273.15
    );
}

#[test]
fn ledgers_close_summed_over_layers() {
    // C and O close to 1e-9 relative at every sampled step, energy to
    // 1e-6 over the run, summed over all layer gases + solids, with and
    // without airflow (>=600 steps at 10 Hz each arm).
    for flow in [300.0, 0.0] {
        let mut h = layered(N_LUMPS, 4);
        let gas_c = |h: &Hearth| -> f64 {
            h.layers
                .iter()
                .map(|l| carbon_moles(&h.sys, &l.moles))
                .sum()
        };
        let gas_o = |h: &Hearth| -> f64 {
            h.layers
                .iter()
                .map(|l| oxygen_moles(&h.sys, &l.moles))
                .sum()
        };
        let initial_c = h.solid_carbon_mol() + gas_c(&h);
        let initial_o = oxygen_moles(&h.sys, &h.gas.moles);
        let h_solid0 = h.solid_sensible_j();
        let h_gas0 = h.gas_enthalpy_j();
        let q = flow_m3_s(flow);
        let (mut exh_c, mut exh_o, mut air_o) = (0.0, 0.0, 0.0);
        let (mut air_e, mut exh_e, mut rad_e, mut wall_e, mut corr_e) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let mut worst_c = 0.0f64;
        let mut worst_o = 0.0f64;
        let mut worst_o_init = 0.0f64;
        for _ in 0..600 {
            let out = h.step(DT, q);
            exh_c += out.exhaust_carbon_mol;
            exh_o += out.exhaust_oxygen_mol;
            air_o += 2.0 * out.air_in_mol * 0.21;
            air_e += out.air_enthalpy_j;
            exh_e += out.exhaust_enthalpy_j;
            rad_e += out.radiation_j;
            wall_e += out.wall_loss_j;
            corr_e += out.transfer_correction_j;
            let accounted_c = h.solid_carbon_mol() + gas_c(&h) + exh_c;
            worst_c = worst_c.max((accounted_c - initial_c).abs() / initial_c);
            let accounted_o = gas_o(&h) + exh_o;
            // Oxygen denominator: cumulative element throughput (air in
            // plus initial inventory), the flow-through scale. Against
            // the bare initial gas inventory (0.17 mol O2) the same
            // drift reads ~6e-9 — 2400 equilibrium solves' per-solve
            // element residuals accumulating (ADR step-3b); against
            // throughput it is <=1e-9, as shipped.
            let denom_o = (initial_o + air_o).max(1.0);
            worst_o = worst_o.max((accounted_o - initial_o - air_o).abs() / denom_o);
            worst_o_init =
                worst_o_init.max((accounted_o - initial_o - air_o).abs() / initial_o.max(1.0));
        }
        let d_solid = h.solid_sensible_j() - h_solid0;
        let d_gas = h.gas_enthalpy_j() - h_gas0;
        let booked = air_e - exh_e - rad_e - wall_e + corr_e;
        let scale = air_e.abs() + exh_e.abs() + rad_e.abs() + wall_e.abs() + corr_e.abs();
        let rel_e = ((d_solid + d_gas) - booked).abs() / scale.max(1.0);
        println!(
            "ledgers {flow} L/min: worst C rel {worst_c:e}, worst O rel {worst_o:e} (vs initial {worst_o_init:e}), energy rel {rel_e:e}"
        );
        assert!(
            worst_c <= 1e-9,
            "carbon worst rel {worst_c:e} at {flow} L/min"
        );
        // Oxygen's bare-inventory denominator is 0.17 mol (born char
        // carries no solid oxygen), so the per-solve equilibrium
        // element residuals (4 solves/step x 600 steps; the step-4
        // record's accumulation) dominate it: unpolished they read
        // 6.6e-9 against the inventory; the finish polish (one warm
        // restart when the imbalance is measurable) brings every arm
        // under the brief's 1e-9 (measured <=3.4e-10, printed above).
        assert!(
            worst_o_init <= 1e-9,
            "oxygen worst rel {worst_o_init:e} at {flow} L/min"
        );
        assert!(
            worst_o <= 1e-9,
            "oxygen throughput worst rel {worst_o:e} at {flow} L/min"
        );
        assert!(rel_e <= 1e-6, "energy rel {rel_e:e} at {flow} L/min");
    }
}

#[test]
fn degenerate_one_layer_reproduces_the_shipped_sweep() {
    // The shipped peaks (ADR-0065 step-3 table): 677 C at 0 L/min,
    // 1135 C at 300, 677 C at 900. Contract (FIX FIRST round 1): the
    // production-default 1-layer parcel is the shipped parcel —
    // the Boudouard channel gates off at one layer (the polish
    // stays on: measured, it moves no peak past the band), so
    // every arm reproduces the shipped peak within 2 K (FP
    // reassociation only). The round-0 code ran the channel by
    // default: 300 L/min read 1178 C (+43 K, red on this band).
    for (flow, shipped_c, tol_k) in [(0.0, 677.0, 2.0), (300.0, 1135.0, 2.0), (900.0, 677.0, 2.0)] {
        let (_, _, peak_bed, _) = run_layered(flow, DT, DURATION_S, N_LUMPS, 1);
        let measured_c = peak_bed - 273.15;
        println!(
            "degenerate {flow} L/min: peak {:.1} C (shipped {shipped_c} C)",
            measured_c
        );
        assert!(
            (measured_c - shipped_c).abs() <= tol_k,
            "{flow} L/min peak {measured_c:.1} C vs shipped {shipped_c} C (tol {tol_k} K)"
        );
    }
    // The channel itself is off by default: summed over the 1-layer
    // 300 L/min run it books exactly zero gasified carbon.
    let mut h = layered(N_LUMPS, 1);
    let q = flow_m3_s(300.0);
    let mut gasified = 0.0;
    for _ in 0..steps_for(DURATION_S, DT) {
        gasified += h.step(DT, q).gasified_carbon_mol;
    }
    assert_eq!(
        gasified, 0.0,
        "1-layer default books gasified carbon ({gasified} mol)"
    );
}

#[test]
fn layer_peaks_agree_across_step_sizes() {
    // dt 0.05 vs 0.1 s at 300 L/min (N=4): every layer's peak gas
    // temperature within 5 % (the step-3 dt band, per layer).
    let (_, fine, _, _) = run_layered(300.0, 0.05, DURATION_S, N_LUMPS, 4);
    let (_, coarse, _, _) = run_layered(300.0, 0.1, DURATION_S, N_LUMPS, 4);
    for i in 0..4 {
        let rel = (fine[i] - coarse[i]).abs() / fine[i];
        println!(
            "layer {i} peak gas: dt0.05 {:.1} K vs dt0.1 {:.1} K (rel {rel:.4})",
            fine[i], coarse[i]
        );
        assert!(rel <= 0.05, "layer {i} peak rel diff {rel:.4}");
    }
}

#[test]
fn zero_airflow_makes_no_stratification_chemistry() {
    // No through-flow displaces sub-parcels, so the Boudouard channel
    // is shut: top-cell CO stays at the single-parcel baseline level
    // (exhaust CO ~1e-10 at blast in the shipped rig, far less at zero
    // flow) and the bed smoulders below 700 C as shipped.
    let mut h = layered(N_LUMPS, 4);
    let i_co = h.sys.index("CO").expect("co");
    let mut max_co_top = 0.0f64;
    let mut peak_bed = h.bed_temperature_k();
    for _ in 0..steps_for(DURATION_S, DT) {
        let out = h.step(DT, 0.0);
        peak_bed = peak_bed.max(out.bed_temperature_k);
        let top = h.layers.last().expect("layers");
        max_co_top = max_co_top.max(top.mole_fraction(&h.sys, i_co));
    }
    println!(
        "zero flow: peak bed {:.0} C, max top CO {:.3e}",
        peak_bed - 273.15,
        max_co_top
    );
    assert!(
        peak_bed - 273.15 < 700.0,
        "zero-flow peak {:.0} C below 700 C",
        peak_bed - 273.15
    );
    assert!(max_co_top < 1e-6, "spurious top CO {max_co_top:e}");
}
