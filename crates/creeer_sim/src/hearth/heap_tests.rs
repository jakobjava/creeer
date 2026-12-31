//! A loose heap's draught, spread and shape (ADR-0127).

use super::super::{Hearth, HearthConfig, HearthLump};
use super::*;
use crate::fuel::{FuelLump, equiv_radius};
use crate::heat_state::SolidHeat;

/// 0.5 kg of 30 mm charcoal loose on a clay floor: `hot` of `count` lumps
/// at `t`, the rest cold.
fn heap(count: usize, hot: usize, t: f64) -> (Heap, Hearth) {
    let data = creeer_data::Data::base();
    let kit = crate::items::kit::Densities::from_data(&data).expect("packs load");
    let row = kit.material("charcoal_light").expect("charcoal row");
    let each = 0.5 / count as f64;
    let r = equiv_radius(each, row.density);
    let lumps = (0..count)
        .map(|k| {
            let mut heat = SolidHeat::born(Some(row));
            let at = if k < hot { t } else { 293.15 };
            (heat.surface_k, heat.core_k) = (at, at);
            HearthLump {
                lump: FuelLump::new(each, &heat, row, r),
                radius_m: r,
                radiation_area_m2: 0.0,
                velocity_scale: 1.0,
            }
        })
        .collect();
    let cfg = HearthConfig {
        volume_m3: 0.0125,
        ambient_k: 293.15,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: 0.1,
        wall_conductance_w_per_k: 0.0,
    };
    let reaction = row.reaction.clone().expect("charcoal reacts");
    let heap = Heap {
        voids: 0.5,
        bulk_density: 0.5 * row.density,
        lump_m: 0.03,
        repose_tan: 0.7,
        most_skin_m2: 0.3,
        floor_m2: 0.3,
        floor_w_m2_k: 20.0,
    };
    let hearth =
        Hearth::new(cfg, lumps, reaction, row.emissivity).with_layer_count(heap.slab_count(0.5));
    (heap, hearth)
}

#[test]
fn a_cold_heap_draws_no_air_and_a_glowing_one_draws_as_open_charcoal_does() {
    let (heap, cold) = heap(200, 0, 0.0);
    // (A mean of equal temperatures lands an ulp off the air's.)
    assert!(heap.draught_m3_s(&cold) < 1e-12);
    let (heap, hot) = self::heap(200, 200, 1000.0);
    let litres = heap.draught_m3_s(&hot) * 60_000.0;
    assert!((60.0..250.0).contains(&litres), "{litres} L/min");
    let (heap, side) = self::heap(200, 20, 1000.0);
    assert!(heap.draught_m3_s(&side) < 0.25 * litres / 60_000.0);
}

#[test]
fn heat_spreads_from_the_lit_side_and_none_is_made() {
    let (heap, mut h) = heap(200, 20, 1000.0);
    let before = h.solid_sensible_j();
    let next = h.lumps[25].lump.temperature_k();
    for _ in 0..600 {
        heap.spread(&mut h, 0.1);
    }
    let after = h.solid_sensible_j();
    assert!(
        (after - before).abs() < 1e-6 * before,
        "{before} -> {after}"
    );
    assert!(h.lumps[25].lump.temperature_k() > next + 50.0);
    let row: Vec<f64> = h.lumps.iter().map(|l| l.lump.temperature_k()).collect();
    assert!(row[0] > row[60] && row[60] > row[190], "{row:?}");
    // A long step (asleep) stays bounded.
    heap.spread(&mut h, 60.0);
    assert!(
        h.lumps
            .iter()
            .all(|l| (293.0..1000.0).contains(&l.lump.temperature_k()))
    );
}

#[test]
fn the_skin_and_the_foot_follow_the_mass() {
    let (heap, mut h) = heap(200, 0, 0.0);
    heap.shape(&mut h);
    let skin: f64 = h.lumps.iter().map(|l| l.radiation_area_m2).sum();
    let foot = h.cfg.bed_cross_section_m2;
    // What shows of the inner heat is less than the slope's own area.
    let slope = heap.cone(0.5).skin_m2();
    assert!(
        skin > 0.3 * slope && skin < 0.6 * slope,
        "{skin} of {slope}"
    );
    assert!(foot > 0.05, "foot {foot}");
    h.lumps.truncate(100);
    heap.shape(&mut h);
    let less: f64 = h.lumps.iter().map(|l| l.radiation_area_m2).sum();
    assert!(h.cfg.bed_cross_section_m2 < foot && less < skin);
}

/// Lit at one side by a glowing tinder's 850 W for 400 s, charcoal catches,
/// the fire crosses the heap by itself, burns the best part of an hour at a
/// dull to bright red, and goes out when too little is left; every joule is
/// booked on the way.
#[test]
fn charcoal_lit_at_one_side_burns_through_by_itself() {
    let (heap, mut h) = heap(222, 0, 0.0);
    let held = |h: &Hearth| h.solid_sensible_j() + h.gas_enthalpy_j();
    let kg = |h: &Hearth| h.lumps.iter().map(|l| l.lump.mass_kg()).sum::<f64>();
    let (before, mut booked, mut most_w) = (held(&h), 0.0, 0.0f64);
    let mut crossed = None;
    for k in 0..36_000 {
        if k < 4000 {
            heap.light(&mut h, 85.0);
            booked += 85.0;
        }
        let o = heap.step(&mut h, 0.1, 0.0);
        booked += o.air_enthalpy_j - o.exhaust_enthalpy_j - o.radiation_j - o.wall_loss_j
            + o.transfer_correction_j;
        most_w = most_w.max(o.oxidised_carbon_mol * 393_522.0 / 0.1);
        let far = h.lumps.last().expect("lumps left").lump.temperature_k();
        if crossed.is_none() && far > 900.0 {
            crossed = Some(k / 10);
        }
        if k == 12_000 {
            let t = h.bed_temperature_k();
            assert!((950.0..1200.0).contains(&t), "{t} K after 20 min");
        }
    }
    let crossed = crossed.expect("the fire crosses the heap");
    assert!((300..1200).contains(&crossed), "crossed in {crossed} s");
    assert!((3000.0..12_000.0).contains(&most_w), "{most_w} W");
    assert!(kg(&h) < 0.15, "{} kg left", kg(&h));
    assert!(h.bed_temperature_k() < 350.0, "it went out");
    let rose = held(&h) - before;
    assert!(
        (rose - booked).abs() < 1.0,
        "{rose} J held, {booked} J booked"
    );
}

/// A spark's worth of heat does not light it: it goes out where it was lit.
#[test]
fn charcoal_warmed_too_little_goes_out() {
    let (heap, mut h) = heap(222, 0, 0.0);
    for k in 0..9000 {
        if k < 300 {
            heap.light(&mut h, 85.0);
        }
        heap.step(&mut h, 0.1, 0.0);
    }
    assert!(h.bed_temperature_k() < 320.0);
}
