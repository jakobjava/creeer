//! Step-4 enclosure tests part 2 (sealed hold/cooling, draft, sleep,
//! formation, perf): helpers shared with `enclosure_tests`.

use crate::enclosure::{EnclosureRegistry, EnclosureSpec, StackLump, VentOpening};
use crate::enclosure_tests::{AMBIENT, LUMP_KG, N_LUMPS, lump_radius, pile_spec, totals};
use crate::fuel::FuelLump;
use crate::fuel_tests::mat;
use crate::hearth_tests::steps_for;
use crate::heat_state::SolidHeat;
use creeer_math::glam::DVec3;

#[test]
fn sealed_core_holds_band_then_cools_twelve_hours_without_reheat() {
    // Sealing-time charge (research 7.1 tending): the front has passed,
    // smoke has cleared, the core is part-carbonised (charred 0.65)
    // and still cooking its remaining virgin wood; air-dry moisture
    // 0.15 mdb (the 2.8.3 charge). Sealed from the first step: no
    // vents, full cover. A virgin charge sealed at a lit temperature
    // spikes +300 K on its one-node exotherm integral (measured in
    // the ADR rejected rigs); the sealing-time state is the state
    // the 450-550 C band describes. Step dt 5 s (caller states dt):
    // the reacting window is minutes, cooling is 12 h, and the
    // parcel solver per-solve element tolerance must not accumulate
    // over 43200 near-static solves (measured: 4e-8 at dt 1 s,
    // 8e-11 at dt 5 s on this rig).
    let start_k = 480.0 + 273.15;
    let spec = pile_spec(0.0, start_k, true, 0.65, 0.15);
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(spec), 1);
    let dt = 5.0;
    let steps = steps_for(12.0 * 3600.0, dt);
    let dry0 = N_LUMPS as f64 * LUMP_KG;
    let initial_c = {
        let h = reg.enclosures()[0].hearth();
        h.solid_carbon_mol() + h.gas.carbon_moles(&h.sys)
    };
    let (h_solid0, h_gas0) = {
        let h = reg.enclosures()[0].hearth();
        (h.solid_sensible_j(), h.gas_enthalpy_j())
    };
    let (mut exhaust_c, mut worst_c) = (0.0, 0.0f64);
    let (mut air_e, mut exh_e, mut rad_e, mut wall_e, mut corr_e) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut window_sum, mut window_n, mut window_max) = (0.0, 0usize, 0.0f64);
    let mut react_done_at: Option<usize> = None;
    let mut temp_at_done = 0.0f64;
    let mut max_after = 0.0f64;
    let mut global_max = 0.0f64;
    for i in 0..steps {
        let out = reg.step(dt);
        let o = &out[0].hearth;
        exhaust_c += o.exhaust_carbon_mol;
        air_e += o.air_enthalpy_j;
        exh_e += o.exhaust_enthalpy_j;
        rad_e += o.radiation_j;
        wall_e += o.wall_loss_j;
        corr_e += o.transfer_correction_j;
        let t_c = o.bed_temperature_k - 273.15;
        global_max = global_max.max(t_c);
        let h = reg.enclosures()[0].hearth();
        let accounted = h.solid_carbon_mol() + h.gas.carbon_moles(&h.sys) + exhaust_c;
        worst_c = worst_c.max((accounted - initial_c).abs() / initial_c);
        let virgin_frac = totals(&reg).1 / dry0;
        if react_done_at.is_none() {
            // Reacting window ends when the virgin is essentially gone
            // (<0.1 % of the dry charge; the charge started 35 % virgin).
            if virgin_frac > 0.001 {
                window_sum += t_c;
                window_n += 1;
                window_max = window_max.max(t_c);
            } else {
                react_done_at = Some(i);
                temp_at_done = t_c;
                max_after = t_c;
            }
        } else {
            max_after = max_after.max(t_c);
        }
    }
    let done_at = react_done_at.expect("reaction completes in 12 h");
    let h = reg.enclosures()[0].hearth();
    let d_solid = h.solid_sensible_j() - h_solid0;
    let d_gas = h.gas_enthalpy_j() - h_gas0;
    let booked = air_e - exh_e - rad_e - wall_e + corr_e;
    let scale = air_e.abs() + exh_e.abs() + rad_e.abs() + wall_e.abs() + corr_e.abs();
    let rel_e = ((d_solid + d_gas) - booked).abs() / scale.max(1.0);
    let window_mean = window_sum / window_n.max(1) as f64;
    let (char_kg, virgin_kg, ash_kg) = totals(&reg);
    println!(
        "sealed: reacting window {:.0} s, window mean core {:.0} C (max {:.0}), global max {:.0} C, \
         temp at done {:.0} C, max after {:.0} C, final {:.0} C; char {:.3} kg, virgin {:.3}, ash {:.3}; \
         carbon worst rel {worst_c:e}, energy rel {rel_e:e}",
        done_at as f64 * dt,
        window_mean,
        window_max,
        global_max,
        temp_at_done,
        max_after,
        h.bed_temperature_k() - 273.15,
        char_kg,
        virgin_kg,
        ash_kg
    );
    assert!(
        worst_c <= 1e-9,
        "enclosure carbon ledger worst rel {worst_c:e}"
    );
    assert!(rel_e <= 1e-6, "enclosure energy ledger rel {rel_e:e}");
    assert!(
        (450.0..=550.0).contains(&window_mean),
        "core holds 450-550 C while reacting (window mean {window_mean:.0} C)"
    );
    assert!(
        global_max <= 550.0,
        "no excursion >550 C (global max {global_max:.0} C)"
    );
    assert!(
        max_after <= temp_at_done + 0.5,
        "no reheat after the reacting window (done {temp_at_done:.1} C, later max {max_after:.1} C)"
    );
}

#[test]
fn taller_vent_stack_drafts_more_air_at_the_same_charge() {
    // Same pile, same vent areas, outlet higher: draft dp = g H drho
    // (research 5.5/B.2) grows with H, inflow with sqrt(dp) through
    // the series orifices. Hot rebuild (773 K bed) so drho is real.
    let build = |outlet_y: f64| -> EnclosureRegistry {
        let mut spec = pile_spec(0.10, 773.15, false, 0.0, 0.0);
        spec.outlet_vents[0].centre.y = outlet_y;
        let mut reg = EnclosureRegistry::default();
        assert_eq!(reg.rebuild(spec), 1);
        reg
    };
    let mut short = build(0.42);
    let mut tall = build(1.42);
    let (ps, pt) = (
        short.enclosures()[0].ports().draft_pressure_pa,
        tall.enclosures()[0].ports().draft_pressure_pa,
    );
    let hs = short.enclosures()[0].ports().vent_height_m;
    let ht = tall.enclosures()[0].ports().vent_height_m;
    let out_s = short.step(0.1);
    let out_t = tall.step(0.1);
    let (qs, qt) = (out_s[0].hearth.air_in_mol, out_t[0].hearth.air_in_mol);
    println!(
        "draft: H {hs:.2} -> {ht:.2} m, dp {ps:.2} -> {pt:.2} Pa, \
         first-step air in {qs:.5} -> {qt:.5} mol (ratio {:.2})",
        qt / qs.max(1e-30)
    );
    assert!(pt > ps, "taller stack, larger draft: {pt:.2} vs {ps:.2} Pa");
    let expect_ratio = (pt / ps).sqrt();
    assert!(
        qt > 1.3 * qs,
        "taller stack draws measurably more air at same charge ({qt:.5} vs {qs:.5} mol)"
    );
    assert!(
        ((qt / qs) - expect_ratio).abs() / expect_ratio <= 0.05,
        "inflow ratio {:.3} vs sqrt(dp ratio) {expect_ratio:.3} (B.2 order)",
        qt / qs
    );
}

#[test]
fn cold_sealed_enclosure_sleeps_bit_identical() {
    let spec = pile_spec(0.0, AMBIENT, true, 0.0, 0.0);
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(spec), 1);
    let fingerprint = |reg: &EnclosureRegistry| -> (Vec<f64>, Vec<f64>, f64, f64, f64) {
        let h = reg.enclosures()[0].hearth();
        (
            h.lumps.iter().map(|x| x.lump.mass_kg()).collect(),
            h.lumps.iter().map(|x| x.lump.temperature_k()).collect(),
            h.gas.temperature_k,
            h.gas.volume_m3,
            h.gas.moles.iter().sum(),
        )
    };
    let before = fingerprint(&reg);
    for _ in 0..100 {
        let out = reg.step(0.1);
        assert!(out[0].sleeping, "cold sealed enclosure sleeps");
    }
    let after = fingerprint(&reg);
    assert_eq!(
        before, after,
        "sleeping state is bit-identical after 100 steps"
    );
}

#[test]
fn contact_and_support_decide_formation() {
    // Two piles apart on the ground form two enclosures; a third pile
    // touching only fuel (no non-fuel support) forms nothing.
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let r = lump_radius();
    let heat = SolidHeat::uniform(AMBIENT);
    let lump_at = |x: f64, supported: bool| StackLump {
        centre: DVec3::new(x, r, 0.0),
        lump: FuelLump::new(LUMP_KG, &heat, &mat("spruce_c24"), r),
        radius_m: r,
        on_nonfuel_support: supported,
    };
    let spec = EnclosureSpec {
        lumps: vec![
            lump_at(0.0, true),
            lump_at(2.0 * r, true),
            lump_at(5.0, true),
            lump_at(5.0 + 2.0 * r, true),
            lump_at(10.0, false),
            lump_at(10.0 + 2.0 * r, false),
        ],
        cover: vec![],
        inlet_vents: vec![],
        outlet_vents: vec![],
        cover_thickness_m: 0.15,
        cover_conductivity_w_per_m_k: 0.6,
        ambient_k: AMBIENT,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        reaction,
        emissivity: material.emissivity,
        walls: Vec::new(),
    };
    let mut reg = EnclosureRegistry::default();
    assert_eq!(
        reg.rebuild(spec),
        2,
        "two supported piles form, the fuel-supported one does not"
    );
    assert_eq!(reg.enclosures()[0].hearth().lumps.len(), 2);
    assert_eq!(reg.enclosures()[1].hearth().lumps.len(), 2);
}

#[test]
fn sixteen_active_enclosures_step_well_inside_budget() {
    // Perf record (no timing assert beyond a generous bound): 16 hot
    // small enclosures stepped at 10 Hz.
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let r = lump_radius();
    let heat = SolidHeat {
        surface_k: 773.15,
        core_k: 773.15,
        moisture_dry: 0.0,
        charred: 0.0,
    };
    let mut lumps = Vec::new();
    for p in 0..16 {
        let ox = p as f64 * 2.0;
        for k in 0..4 {
            lumps.push(StackLump {
                centre: DVec3::new(ox + (k % 2) as f64 * 2.0 * r, r, (k / 2) as f64 * 2.0 * r),
                lump: FuelLump::new(LUMP_KG, &heat, &material, r),
                radius_m: r,
                on_nonfuel_support: k < 2,
            });
        }
    }
    let spec = EnclosureSpec {
        lumps,
        cover: vec![],
        inlet_vents: vec![VentOpening {
            centre: DVec3::new(0.0, 0.03, 0.3),
            radius_m: 0.015,
            discharge_coeff: 0.6,
        }],
        outlet_vents: vec![VentOpening {
            centre: DVec3::new(0.0, 0.42, 0.0),
            radius_m: 0.045,
            discharge_coeff: 0.6,
        }],
        cover_thickness_m: 0.15,
        cover_conductivity_w_per_m_k: 0.6,
        ambient_k: AMBIENT,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        reaction,
        emissivity: material.emissivity,
        walls: Vec::new(),
    };
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(spec), 16);
    let start = std::time::Instant::now();
    for _ in 0..200 {
        reg.step(0.1);
    }
    let ms_per_step = start.elapsed().as_secs_f64() * 1000.0 / 200.0;
    println!("16 enclosures x 4 lumps at dt 0.1 s: {ms_per_step:.3} ms/step");
    assert!(
        ms_per_step < 10.0,
        "generous bound only: {ms_per_step:.2} ms/step"
    );
}
