//! Step 3b (ADR-0065 addendum): the stratified parcel — tanks-in-series
//! gas cells along the path on the step-3 charcoal rig (20 x 50 g born-char
//! lumps, lit 950 K, sweep 0/100/300/600/900 L/min). Bands marked
//! "measured" were read off bench runs of this rig, then pinned; the Da
//! derivation behind the revised inlet band is in the ADR addendum.

use crate::fuel_tests::mat;
use crate::hearth::{Hearth, carbon_moles, oxygen_moles};
use crate::hearth_tests::{DT, DURATION_S, N_LUMPS, build_hearth, flow_m3_s, steps_for};
use crate::fuel::{FuelLump, equiv_radius};
use crate::hearth::HearthLump;
use crate::heat_state::SolidHeat;
use std::time::Instant;

/// A rig hearth restated with `layers` gas cells along the path.
fn layered(n_lumps: usize, layers: usize) -> Hearth {
    build_hearth(n_lumps).with_layer_count(layers)
}

/// (O2 mole fractions, CO mole fractions, gas temperatures) per layer now.
fn profile(h: &Hearth) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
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
fn run_layered(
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
            *p = p.max(*t);
        }
    }
    let us = start.elapsed().as_secs_f64() * 1e6 / steps as f64;
    (h, peak_layer, peak_bed, us)
}

#[test]
fn stratification_at_the_hot_band() {
    // Sustained 300 L/min (the 200-400 hot band's sampled flow): oxygen
    // is consumed along the path while CO is made above the combustion
    // cell and never consumed again. Measured bands (bench, this rig):
    // inlet-cell O2 strongly depleted vs the 0.21 inflow but far from
    // zero (Da argument in the ADR), top-cell O2 below 0.02, top-cell
    // CO at or above 0.10, CO non-decreasing along the path.
    let (h, peaks, peak_bed, us) = run_layered(300.0, DT, DURATION_S, N_LUMPS, 4);
    let (o2, co, t) = profile(&h);
    println!(
        "300 L/min N=4: peak bed {:.0} C, {:.1} us/step; final profile:",
        peak_bed - 273.15,
        us
    );
    for i in 0..o2.len() {
        println!(
            "  layer {i}: gas {:.0} C (peak {:.0} C), O2 {:.4}, CO {:.4}",
            t[i] - 273.15,
            peaks[i] - 273.15,
            o2[i],
            co[i]
        );
    }
    assert!(o2[0] < 0.17, "inlet cell depleted vs inflow (measured {:.4})", o2[0]);
    for w in o2.windows(2) {
        assert!(w[1] < w[0], "O2 decreases along the path ({:.4} -> {:.4})", w[0], w[1]);
    }
    assert!(o2[3] < 0.02, "top cell O2 {:.4} below 0.02", o2[3]);
    assert!(co[3] >= 0.10, "top cell CO {:.4} at or above 0.10", co[3]);
    for w in co.windows(2) {
        assert!(w[1] >= w[0] - 1e-9, "CO non-decreasing ({:.4} -> {:.4})", w[0], w[1]);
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
            h.layers.iter().map(|l| carbon_moles(&h.sys, &l.moles)).sum()
        };
        let gas_o = |h: &Hearth| -> f64 {
            h.layers.iter().map(|l| oxygen_moles(&h.sys, &l.moles)).sum()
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
            worst_o = worst_o.max((accounted_o - initial_o - air_o).abs() / initial_o.max(1.0));
        }
        let d_solid = h.solid_sensible_j() - h_solid0;
        let d_gas = h.gas_enthalpy_j() - h_gas0;
        let booked = air_e - exh_e - rad_e - wall_e + corr_e;
        let scale = air_e.abs() + exh_e.abs() + rad_e.abs() + wall_e.abs() + corr_e.abs();
        let rel_e = ((d_solid + d_gas) - booked).abs() / scale.max(1.0);
        println!(
            "ledgers {flow} L/min: worst C rel {worst_c:e}, worst O rel {worst_o:e}, energy rel {rel_e:e}"
        );
        assert!(worst_c <= 1e-9, "carbon worst rel {worst_c:e} at {flow} L/min");
        assert!(worst_o <= 1e-9, "oxygen worst rel {worst_o:e} at {flow} L/min");
        assert!(rel_e <= 1e-6, "energy rel {rel_e:e} at {flow} L/min");
    }
}

#[test]
fn degenerate_one_layer_reproduces_the_shipped_sweep() {
    // The shipped peaks (ADR-0065 step-3 table): 677 C at 0 L/min,
    // 1135 C at 300, 677 C at 900. The 1-layer strata must reproduce
    // them within the stated 15 K tolerance (same arithmetic order by
    // construction; the tolerance covers FP reassociation only).
    for (flow, shipped_c) in [(0.0, 677.0), (300.0, 1135.0), (900.0, 677.0)] {
        let (_, _, peak_bed, _) = run_layered(flow, DT, DURATION_S, N_LUMPS, 1);
        let measured_c = peak_bed - 273.15;
        println!("degenerate {flow} L/min: peak {:.1} C (shipped {shipped_c} C)", measured_c);
        assert!(
            (measured_c - shipped_c).abs() <= 15.0,
            "{flow} L/min peak {measured_c:.1} C vs shipped {shipped_c} C"
        );
    }
}

#[test]
fn layer_peaks_agree_across_step_sizes() {
    // dt 0.05 vs 0.1 s at 300 L/min (N=4): every layer's peak gas
    // temperature within 5 % (the step-3 dt band, per layer).
    let (_, fine, _, _) = run_layered(300.0, 0.05, DURATION_S, N_LUMPS, 4);
    let (_, coarse, _, _) = run_layered(300.0, 0.1, DURATION_S, N_LUMPS, 4);
    for i in 0..4 {
        let rel = (fine[i] - coarse[i]).abs() / fine[i];
        println!("layer {i} peak gas: dt0.05 {:.1} K vs dt0.1 {:.1} K (rel {rel:.4})", fine[i], coarse[i]);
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
    assert!(peak_bed - 273.15 < 700.0, "zero-flow peak {:.0} C below 700 C", peak_bed - 273.15);
    assert!(max_co_top < 1e-6, "spurious top CO {max_co_top:e}");
}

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
    let mut h = Hearth::new(crate::hearth_tests::rig_config(), lumps, reaction, material.emissivity)
        .with_layer_count(4);
    h.set_lump_path_fraction(N_LUMPS, probe_fraction);
    h
}

#[test]
fn a_probe_lump_reads_its_own_layers_gas() {
    // The S3 usability proof: the same probe char lump seated in the
    // top cell sees CO-rich, O2-free gas and (almost) does not oxidise,
    // while seated in the inlet cell it sees O2-bearing gas and burns.
    let run = |probe_fraction: f64| -> (f64, f64, f64, f64) {
        let mut h = probe_hearth(probe_fraction);
        let q = flow_m3_s(300.0);
        let probe_start = h.lumps[N_LUMPS].lump.char_kg();
        let mut probe_peak = h.lumps[N_LUMPS].lump.temperature_k();
        for _ in 0..steps_for(DURATION_S, DT) {
            h.step(DT, q);
            probe_peak = probe_peak.max(h.lumps[N_LUMPS].lump.temperature_k());
        }
        let i_o2 = h.sys.index("O2").expect("o2");
        let i_co = h.sys.index("CO").expect("co");
        let top = h.gas_at(0.95);
        let inlet = h.gas_at(0.05);
        let burnt = probe_start - h.lumps[N_LUMPS].lump.char_kg();
        (
            burnt,
            probe_peak,
            inlet.mole_fraction(&h.sys, i_o2),
            top.mole_fraction(&h.sys, i_co),
        )
    };
    let (burnt_top, peak_top, o2_inlet, co_top) = run(0.95);
    let (burnt_inlet, peak_inlet, _, _) = run(0.05);
    println!(
        "probe: top burnt {burnt_top:.5} kg (peak {:.0} K), inlet burnt {burnt_inlet:.5} kg (peak {:.0} K); inlet O2 {o2_inlet:.4}, top CO {co_top:.4}",
        peak_top, peak_inlet
    );
    assert!(co_top >= 0.10, "top gas CO {co_top:.4}");
    assert!(o2_inlet > 0.03, "inlet gas still bears O2 ({o2_inlet:.4})");
    assert!(
        burnt_inlet > 5.0 * burnt_top.max(1e-9),
        "inlet probe oxidises ({burnt_inlet:.5} kg) far beyond the top probe ({burnt_top:.5} kg)"
    );
    assert!(burnt_top < 0.002, "top probe barely oxidises ({burnt_top:.5} kg of 0.05)");
    assert!(
        peak_inlet > peak_top,
        "inlet probe heats on its own oxidation ({peak_inlet:.0} K vs {peak_top:.0} K)"
    );
}

#[test]
fn strata_step_meets_the_perf_budget() {
    // Worst server tick budget 5 ms; the strata step for the reference
    // rig (N=4, 20 lumps) must measure <= 0.5 ms at 10 Hz (sites
    // measured 0.081 ms for 4 sites on the 1-layer parcel).
    let (_, _, _, us) = run_layered(300.0, DT, 60.0, N_LUMPS, 4);
    println!("strata step N=4 mean {us:.1} us/step");
    assert!(us <= 500.0, "strata step {us:.1} us over the 0.5 ms budget");
}

#[test]
fn layer_count_converges_toward_plug_flow() {
    // Tanks-in-series: more cells, less back-mixing. Top-cell O2 must
    // fall (and top CO not collapse) as N goes 2 -> 4 -> 8 at 300
    // L/min; the 4-to-8 change must be smaller than the 2-to-4 change
    // (the plateau the ADR's N=4 choice rests on).
    let mut tops: Vec<(f64, f64)> = Vec::new();
    for n in [2usize, 4, 8] {
        let (h, _, peak_bed, us) = run_layered(300.0, DT, DURATION_S, N_LUMPS, n);
        let (o2, co, _) = profile(&h);
        println!(
            "N={n}: peak bed {:.0} C, top O2 {:.4}, top CO {:.4}, {us:.1} us/step",
            peak_bed - 273.15,
            o2[n - 1],
            co[n - 1]
        );
        tops.push((o2[n - 1], co[n - 1]));
    }
    assert!(tops[1].0 < tops[0].0 && tops[2].0 < tops[1].0, "top O2 falls with N: {tops:?}");
    assert!(tops[2].1 >= 0.10, "top CO at N=8 {:.4}", tops[2].1);
    let d24 = (tops[0].0 - tops[1].0).abs();
    let d48 = (tops[1].0 - tops[2].0).abs();
    assert!(d48 < d24, "convergence plateau: |4->8| {d48:.4} < |2->4| {d24:.4}");
}
