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
    let row = kit.material("charcoal_wood").expect("charcoal row");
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
    let hearth = Hearth::new(cfg, lumps, reaction, row.emissivity);
    let heap = Heap {
        voids: 0.4,
        bulk_density: 0.6 * row.density,
        lump_m: 0.03,
        repose_tan: 0.7,
        most_skin_m2: 0.3,
        floor_m2: 0.3,
        floor_w_m2_k: 20.0,
    };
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
    assert!(skin > foot && foot > 0.05, "skin {skin}, foot {foot}");
    h.lumps.truncate(100);
    heap.shape(&mut h);
    assert!(h.cfg.bed_cross_section_m2 < foot);
}
