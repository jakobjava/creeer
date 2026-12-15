//! G3.2 step 7 (research 8 step 7): the crack -> leak -> sag chain on
//! the enclosure registry, and the no-walls path staying bit-identical
//! to step 4. Rig: the step-4 pile (18 x 1 kg spruce lumps lit at
//! 425 C, stated vents, full cover) plus one clay_fired wall solid
//! (face 2 m2, L 0.20 m). The wall is first driven past its row
//! service limit (1050 C) on a standalone island at a 1200 C cavity;
//! the measured damage fraction seeds the rebuild that books the
//! leak port. The sag band is stated before the runs: the damaged
//! bed ends >= 50 K below the identical undamaged-wall control.

use crate::enclosure::{EnclosureRegistry, WallBuild, WallIsland, WallSolid};
use crate::enclosure_tests::pile_spec;
use crate::fuel_tests::mat;
use crate::solid::{FaceSurface, SolidBase, SolidBody};
use creeer_math::det;
use creeer_math::glam::DVec3;

const AMBIENT: f64 = 293.15;

fn clay_wall(damage: f64) -> WallSolid {
    let s = det::pow(2.0, 0.5) / 2.0;
    let material = mat("clay_fired");
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(s, s, 0.10),
            surface: FaceSurface::CutWood,
        },
        "clay_fired",
        material.density,
        None,
    );
    WallSolid {
        solid,
        material,
        damage,
    }
}

/// Damage a clay wall accumulates with its inner node past the row
/// service limit (1050 C) under a 1473 K cavity: the standalone drive
/// of brief test 4's first link.
fn driven_damage() -> f64 {
    let wall = clay_wall(0.0);
    let mut island = WallIsland::new(
        std::slice::from_ref(&wall),
        &WallBuild {
            ambient_k: AMBIENT,
            pressure_pa: 101_325.0,
            gravity: 9.81,
            contents_area_m2: 2.0,
            contents_emissivity: 0.9,
            cavity_k: Some(1473.15),
        },
    );
    // Drive until the service damage itself is substantial (the
    // inner node approaches the 1473 K cavity; loss at 1450 K is
    // (1450-1323)/1323 ~ 0.096 by the stated mapping).
    for _ in 0..30000 {
        island.step(10.0, None);
        if island.damage(0) >= 0.09 {
            break;
        }
    }
    let d = island.damage(0);
    assert!(
        island.inner_k(0) > 1323.15 && d > 0.05,
        "inner node past the service limit damages the wall: inner {:.0} K damage {d:.4}",
        island.inner_k(0)
    );
    d
}

#[allow(clippy::cast_possible_truncation)] // whole steps at dt 1 s (hearth rigs' pattern)
fn run_pile(wall_damage: f64, seconds: f64) -> (EnclosureRegistry, f64, f64) {
    let mut spec = pile_spec(0.0, 425.0 + 273.15, false, 0.0, 0.0);
    spec.walls = vec![clay_wall(wall_damage)];
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(spec), 1, "one pile, one enclosure");
    let leak = reg.enclosures()[0].ports().leak_area_m2;
    let (mut air_e, mut exh_e, mut corr_e, mut amb_e) = (0.0, 0.0, 0.0, 0.0);
    let wall0 = reg.enclosures()[0]
        .walls()
        .expect("walls stated")
        .stored_joules();
    let (solid0, gas0) = {
        let h = reg.enclosures()[0].hearth();
        (h.solid_sensible_j(), h.gas_enthalpy_j())
    };
    let steps = (seconds / 1.0).round() as usize;
    let mut peak_bed = 0.0f64;
    for _ in 0..steps {
        peak_bed = peak_bed.max(reg.enclosures()[0].hearth().bed_temperature_k());
        let out = reg.step(1.0);
        air_e += out[0].hearth.air_enthalpy_j;
        exh_e += out[0].hearth.exhaust_enthalpy_j;
        corr_e += out[0].hearth.transfer_correction_j;
        amb_e += out[0].wall_to_ambient_j;
    }
    let enc = &reg.enclosures()[0];
    let bed_c = enc.hearth().bed_temperature_k() - 273.15;
    // Combined ledger: solid + gas + wall against named flows. The
    // cavity-to-wall joules are internal (bed deduction = wall
    // receipt), so they cancel; what leaves is air in, exhaust out
    // and the wall's own loss to ambient.
    let actual = (enc.hearth().solid_sensible_j() - solid0)
        + (enc.hearth().gas_enthalpy_j() - gas0)
        + (enc.walls().expect("walls").stored_joules() - wall0);
    let booked = air_e - exh_e + corr_e - amb_e;
    let scale = air_e.abs() + exh_e.abs() + corr_e.abs() + amb_e.abs();
    let rel = (actual - booked).abs() / scale.max(1.0);
    println!(
        "wall damage seed {wall_damage:.4}: leak port {leak:.4} m2, final bed {bed_c:.0} C, peak bed {:.0} C, combined energy rel {rel:.1e}",
        peak_bed - 273.15
    );
    assert!(
        rel <= 1e-6,
        "combined solid+gas+wall ledger closes: rel {rel:.1e} (actual {actual:.0} booked {booked:.0})"
    );
    (reg, leak, bed_c)
}

#[test]
fn crack_leak_sag_chain() {
    let damage = driven_damage();
    // Control: identical pile and wall, no seeded damage. Damaged:
    // the rebuild books a leak port from the measured damage.
    let (control, control_leak, control_bed) = run_pile(0.0, 1200.0);
    let (cracked, cracked_leak, cracked_bed) = run_pile(damage, 1200.0);
    let wall_leak = cracked_leak - control_leak;
    println!(
        "driven damage {damage:.4}: control leak {control_leak:.5} m2 bed {control_bed:.0} C; \
         cracked leak {cracked_leak:.5} m2 (wall share {wall_leak:.5}) bed {cracked_bed:.0} C"
    );
    assert!(
        wall_leak > 0.0,
        "rebuild books a leak port from the damage: {wall_leak:.5} m2"
    );
    assert!(
        cracked_bed <= control_bed - 50.0,
        "gas/bed sags vs the undamaged control by >= 50 K: {cracked_bed:.0} vs {control_bed:.0} C"
    );
    let _ = (&control, &cracked);
}

#[test]
fn no_walls_keeps_the_step4_golden_values() {
    // Step-4 golden values (fix-round minor 9): the no-walls path
    // is pinned to concrete numbers from the step-4 rig at the
    // pre-fix base (cavity->ambient numbers in ADR-0065 step-7
    // addendum; the step-4 sweep's sealed arm reads char 5.223 kg,
    // peak bed 759 C at 6 h on this same rig). Short-run goldens
    // below were measured on `5c9675a2` before the fix round; the
    // stated-path physics must not move them. Wall output fields
    // stay zero throughout.
    let spec = pile_spec(0.0, 425.0 + 273.15, false, 0.0, 0.0);
    assert!(spec.walls.is_empty(), "the step-4 helper states no walls");
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(spec), 1);
    let enc = &reg.enclosures()[0];
    assert!(enc.walls().is_none(), "no walls stated, no wall island");
    let p = enc.ports();
    assert!(
        p.leak_area_m2.abs() < 1e-12,
        "full cover: leak {}",
        p.leak_area_m2
    );
    assert!(
        (p.draft_pressure_pa - 2.661876338200).abs() < 1e-9,
        "step-4 draft golden: {} Pa",
        p.draft_pressure_pa
    );
    assert!(
        (p.vent_height_m - 0.39).abs() < 1e-12,
        "vent height {}",
        p.vent_height_m
    );
    assert!(
        (p.inlet.area_m2 - 0.001413716694).abs() < 1e-12,
        "inlet area {}",
        p.inlet.area_m2
    );
    let mut wall_fields_zero = true;
    for _ in 0..600 {
        let out = reg.step(1.0);
        wall_fields_zero &=
            out[0].cavity_to_wall_j.abs() < 1e-12 && out[0].wall_to_ambient_j.abs() < 1e-12;
    }
    assert!(
        wall_fields_zero,
        "wall output fields zero on the no-walls path"
    );
    let h = reg.enclosures()[0].hearth();
    let (char_kg, virgin_kg, ash_kg) = crate::enclosure_tests::totals(&reg);
    assert!(
        (h.bed_temperature_k() - 1_002.423_035_760_68).abs() < 1e-6,
        "step-4 golden bed after 600 s: {} K",
        h.bed_temperature_k()
    );
    assert!(
        (h.gas.temperature_k - 891.111261838744).abs() < 1e-6,
        "step-4 golden gas after 600 s: {} K",
        h.gas.temperature_k
    );
    assert!(
        (char_kg - 5.213306367913).abs() < 1e-9,
        "step-4 golden char after 600 s: {char_kg} kg"
    );
    assert!(virgin_kg.abs() < 1e-12, "virgin left {virgin_kg}");
    assert!((ash_kg - 0.144).abs() < 1e-9, "ash {ash_kg} kg");
    // Additional determinism assert (not a substitute for goldens):
    // a second identical rebuild steps bit-identically.
    let mut reg2 = EnclosureRegistry::default();
    assert_eq!(
        reg2.rebuild(pile_spec(0.0, 425.0 + 273.15, false, 0.0, 0.0)),
        1
    );
    for _ in 0..600 {
        reg2.step(1.0);
    }
    assert_eq!(
        reg2.enclosures()[0].hearth().bed_temperature_k().to_bits(),
        h.bed_temperature_k().to_bits(),
        "identical rebuilds, identical beds"
    );
}

#[test]
fn multi_component_walls_pin_current_duplication() {
    // Fix-round minor 6, option (b) pin: today every component
    // builds its own wall island from the same stated walls, so
    // the booked wall leak (and sink) is duplicated per component
    // — non-conserving system-wide. This test pins that current
    // booking; when the step-8 hook owns a single island this
    // test must change visibly. See ADR-0065 step-7 addendum.
    use crate::enclosure::{EnclosureSpec, StackLump};
    use crate::enclosure_tests::lump_radius;
    use crate::fuel::FuelLump;
    use crate::heat_state::SolidHeat;
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let r = lump_radius();
    let heat = SolidHeat::uniform(AMBIENT);
    let lump_at = |x: f64| StackLump {
        centre: DVec3::new(x, r, 0.0),
        lump: FuelLump::new(1.0, &heat, &material, r),
        radius_m: r,
        on_nonfuel_support: true,
    };
    let spec = EnclosureSpec {
        lumps: vec![
            lump_at(0.0),
            lump_at(2.0 * r),
            lump_at(5.0),
            lump_at(5.0 + 2.0 * r),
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
        walls: vec![clay_wall(0.10)],
    };
    let mut reg = EnclosureRegistry::default();
    assert_eq!(
        reg.rebuild(spec),
        2,
        "two supported piles form two enclosures"
    );
    let (e0, e1) = (&reg.enclosures()[0], &reg.enclosures()[1]);
    assert!(
        e0.walls().is_some() && e1.walls().is_some(),
        "each component clones the island"
    );
    let (l0, l1) = (e0.ports().leak_area_m2, e1.ports().leak_area_m2);
    println!("pin: per-component booked leaks {l0:.6} / {l1:.6} m2 (wall share 0.2 m2 each)");
    assert!(
        (l0 - l1).abs() < 1e-12,
        "identical components book identical leaks: {l0} vs {l1}"
    );
    assert!(
        l0 >= 0.2 && l1 >= 0.2,
        "each component books the full wall leak (0.10 damage x 2 m2 face): {l0:.4} / {l1:.4}"
    );
}
