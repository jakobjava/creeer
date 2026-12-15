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
fn no_walls_keeps_the_step4_path_bit_identical() {
    // A spec stating no walls takes the stated-conductance path:
    // no wall island, ports from coverage/vents alone, and two
    // identical rebuilds step bit-identically.
    let mut beds = Vec::new();
    for _ in 0..2 {
        let spec = pile_spec(0.10, 425.0 + 273.15, false, 0.0, 0.0);
        assert!(spec.walls.is_empty(), "the step-4 helper states no walls");
        let mut reg = EnclosureRegistry::default();
        assert_eq!(reg.rebuild(spec), 1);
        assert!(
            reg.enclosures()[0].walls().is_none(),
            "no walls stated, no wall island"
        );
        for _ in 0..10 {
            reg.step(1.0);
        }
        beds.push(reg.enclosures()[0].hearth().bed_temperature_k().to_bits());
    }
    assert_eq!(beds[0], beds[1], "identical rebuilds, identical beds");
}
