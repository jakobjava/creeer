//! G3.2 step 7 (research 2.4/2.8.2/5.4/8 step 7): kiln wall solids as
//! thermal nodes, the hollow-piece crucible link, and refractory
//! damage hooks. Rig numbers are stated per test; expected values come
//! from the pack rows and the 2.4 conduction table, never fitted here.

use crate::enclosure::{WallBuild, WallIsland, WallSolid, wall_face_area_m2};
use crate::fuel_tests::mat;
use crate::heat_state::{Lump, SolidHeat, apply_bond_damage};
use crate::solid::{FaceSurface, STEM_SIDES, SolidBase, SolidBody, StemRing};
use creeer_math::det;
use creeer_math::glam::DVec3;
use std::time::Instant;

const AMBIENT: f64 = 293.15;
const PRESSURE: f64 = 101_325.0;

fn slab(id: &str, hx: f64, hy: f64, hz: f64) -> (SolidBody, creeer_materials::Material) {
    let material = mat(id);
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(hx, hy, hz),
            surface: FaceSurface::CutWood,
        },
        id,
        material.density,
        None,
    );
    (solid, material)
}

fn wall(id: &str, hx: f64, hy: f64, hz: f64, damage: f64) -> WallSolid {
    let (solid, material) = slab(id, hx, hy, hz);
    WallSolid {
        solid,
        material,
        damage,
    }
}

fn build() -> WallBuild {
    WallBuild {
        ambient_k: AMBIENT,
        pressure_pa: PRESSURE,
        gravity: 9.81,
        contents_area_m2: 2.0,
        contents_emissivity: 0.9,
        cavity_k: Some(AMBIENT + 900.0),
    }
}

/// Steady wall loss of one slab in a 900 K cavity-to-ambient rig.
/// Returns (conductionlink flux, outer-face loss, inner K, outer K,
/// ledger imbalance). The two fluxes are measured independently:
/// the conduction link from the node temperatures, the outer loss
/// from the outer node's own convection+radiation to ambient — at
/// steady state they must agree (the island sleeps at steady state,
/// so a ledger-rate window would read the sleep, not the flux).
fn steady_loss(id: &str, hz: f64) -> (f64, f64, f64, f64, f64) {
    use crate::heat_state::surface_area;
    use creeer_thermal::{Medium, Shape, coefficient};
    let s = det::pow(2.0, 0.5) / 2.0; // face (2s)^2 = 2 m2
    let w = wall(id, s, s, hz, 0.0);
    assert!(
        (wall_face_area_m2(&w.solid) - 2.0).abs() < 1e-9,
        "rig face is 2 m2 (measured {})",
        wall_face_area_m2(&w.solid)
    );
    let mut island = WallIsland::new(std::slice::from_ref(&w), &build());
    for _ in 0..12000 {
        island.step(20.0, None);
    }
    let (inner, outer) = (island.inner_k(0), island.outer_k(0));
    let k_mean = w.material.conductivity.at(0.5 * (inner + outer));
    let q_cond = k_mean * 2.0 * (inner - outer) / (2.0 * hz);
    let outer_area = 0.5 * surface_area(&w.solid);
    let d = det::cbrt(6.0 * w.solid.volume() / std::f64::consts::PI);
    let h = coefficient(
        &Medium::air(),
        Shape::Sphere(d),
        outer,
        AMBIENT,
        PRESSURE,
        0.0,
        9.81,
    );
    let q_outer = h * outer_area * (outer - AMBIENT)
        + w.material.emissivity
            * creeer_thermal::STEFAN_BOLTZMANN
            * outer_area
            * (det::pow(outer, 4.0) - det::pow(AMBIENT, 4.0));
    let imbalance = island
        .network()
        .ledger()
        .relative_imbalance(island.stored_joules());
    (q_cond, q_outer, inner, outer, imbalance)
}

#[test]
fn wall_loss_steady_state_matches_section_2_4() {
    // 2.4 table: clay brick k 0.8, L 0.20, A 2 m2, dT 900 K -> 7.2 kW;
    // granite k 2.5 nominal, L 0.30 -> 15.0 kW. The granite row's own
    // k(T) falls 2.9 -> 1.9 W/(m K) by 600 C, so its formula value at
    // the measured wall mean temperature is asserted alongside the
    // table band (both stated; see ADR-0065 step-7 addendum).
    let (qc, qc_out, ic, oc, imb_c) = steady_loss("clay_fired", 0.10);
    let (qg, qg_out, ig, og, imb_g) = steady_loss("granite", 0.15);
    let k_clay = mat("clay_fired").conductivity.at(0.5 * (ic + oc));
    let k_gran = mat("granite").conductivity.at(0.5 * (ig + og));
    // 2.4 formula at the measured wall mean temperature and the
    // rig's total 900 K cavity-to-ambient difference.
    let total_c = k_clay * 2.0 * 900.0 / 0.20;
    let total_g = k_gran * 2.0 * 900.0 / 0.30;
    println!(
        "clay: Qcond {qc:.0} W Qouter {qc_out:.0} W (table 7200; kAdT/L {total_c:.0}), inner {:.0} C outer {:.0} C, k {k_clay:.2}",
        ic - 273.15,
        oc - 273.15
    );
    println!(
        "granite: Qcond {qg:.0} W Qouter {qg_out:.0} W (table 15000 at k 2.5; row-formula {total_g:.0} at k {k_gran:.2}), inner {:.0} C outer {:.0} C",
        ig - 273.15,
        og - 273.15
    );
    assert!(
        imb_c.abs() < 1e-9 && imb_g.abs() < 1e-9,
        "heat ledgers close"
    );
    assert!(
        (qc_out - qc).abs() <= 0.10 * qc && (qg_out - qg).abs() <= 0.10 * qg,
        "steady: outer loss equals conduction flux ({qc:.0}/{qc_out:.0}, {qg:.0}/{qg_out:.0} W)"
    );
    assert!(
        (qc - total_c).abs() <= 0.25 * total_c,
        "clay steady loss {qc:.0} W within 25% of kAdT/L {total_c:.0} W"
    );
    assert!(
        (qg - total_g).abs() <= 0.25 * total_g,
        "granite steady loss {qg:.0} W within 25% of row-k formula {total_g:.0} W"
    );
    assert!(
        (5400.0..=9000.0).contains(&qc),
        "clay within 25% of the 7.2 kW table value: {qc:.0} W"
    );
    // RED on the pre-fix rig (blocker 2): the 15.0 kW nominal must
    // hold at the rig as stated. This assert is restored properly
    // on the calibrated dWall rig in the fix commit; here it proves
    // the cavity-to-ambient rig cannot stand in for the table.
    assert!(
        (11250.0..=18750.0).contains(&qg),
        "granite within 25% of the 15.0 kW table value: {qg:.0} W"
    );
    assert!(
        qg > 1.4 * qc,
        "stone loses measurably more than clay at the same rig: {qg:.0} vs {qc:.0} W"
    );
}

fn cycled_lump(id: &str) -> (u32, f64) {
    let (mut solid, material) = slab(id, 0.1, 0.1, 0.1);
    solid.heat = SolidHeat::cold();
    let mut lump = Lump::from_solid(
        &solid,
        &material,
        AMBIENT,
        AMBIENT,
        PRESSURE,
        9.81,
        crate::heat_state::AmbientLink::StillAir,
    );
    assert!(lump.two_node(), "a 20 cm block splits surface/core");
    let mean = |l: &Lump| 0.25 * l.surface_k() + 0.75 * l.core_k();
    for _cycle in 0..3 {
        lump.set_ambient_k(700.0 + 273.15);
        for _ in 0..20000 {
            lump.step(5.0);
            if mean(&lump) > 880.0 {
                break;
            }
        }
        assert!(mean(&lump) > 880.0, "{id} heats through the inversion");
        lump.set_ambient_k(AMBIENT);
        for _ in 0..20000 {
            lump.step(5.0);
            if mean(&lump) < 800.0 {
                break;
            }
        }
        assert!(mean(&lump) < 800.0, "{id} cools back through it");
    }
    (lump.inversion_cycles(), lump.damage_inversion())
}

#[test]
fn inversion_cycles_damage_granite_not_clay() {
    // Definition (stated): a completed cycle is a crossing of the
    // row inversion temperature (mass-weighted mean node temperature)
    // in one direction followed by a crossing back. Granite carries
    // inversion (573 C, dV/V 0.01); clay_fired states none. Each
    // completed cycle adds the row's volume jump as damage.
    let (cycles_g, dmg_g) = cycled_lump("granite");
    let (cycles_c, dmg_c) = cycled_lump("clay_fired");
    println!(
        "granite cycles {cycles_g} inversion damage {dmg_g:.4}; clay cycles {cycles_c} damage {dmg_c:.4}"
    );
    assert_eq!(cycles_g, 3, "three 20<->700 C cycles completed");
    assert_eq!(cycles_c, 0, "clay states no inversion: no cycles counted");
    assert!(
        dmg_g > dmg_c && dmg_g > 0.0,
        "inversion damage accumulates on granite only: {dmg_g:.4} vs {dmg_c:.4}"
    );
    assert!(
        (dmg_g - 3.0 * 0.01).abs() < 1e-12,
        "each cycle adds the row jump 0.01: {dmg_g:.6}"
    );
}

/// Gradient damage of a thick clay block (0.2 m cube, two-node
/// lump) heated by its surroundings: `amb_of(t)` states the ramp,
/// both arms stop at the same peak core temperature (900 K).
fn gradient_damage(amb_of: &dyn Fn(f64) -> f64, max_s: f64, dt: f64) -> f64 {
    let (mut solid, material) = slab("clay_fired", 0.1, 0.1, 0.1);
    solid.heat = SolidHeat::cold();
    let mut lump = Lump::from_solid(
        &solid,
        &material,
        AMBIENT,
        AMBIENT,
        PRESSURE,
        9.81,
        crate::heat_state::AmbientLink::StillAir,
    );
    let mut t = 0.0;
    let mut max_grad = 0.0f64;
    while t < max_s && lump.core_k() < 900.0 {
        lump.set_ambient_k(amb_of(t));
        lump.step(dt);
        t += dt;
        max_grad = max_grad.max((lump.surface_k() - lump.core_k()).abs());
    }
    assert!(
        lump.core_k() >= 900.0,
        "block reaches the stated peak core temperature ({:.0} K, max gradient {max_grad:.0} K)",
        lump.core_k()
    );
    println!("  grad rig ended t {t:.0} s, max gradient {max_grad:.0} K");
    lump.damage_gradient()
}

#[test]
fn gradient_shock_damages_fast_ramp_more_than_slow() {
    // Same thick clay wall specimen, same peak core temperature
    // (900 K): surroundings stepped straight to 973 K drive the
    // shell-core gradient past the row shock_gradient (350 K) while
    // the core lags; the same peak reached over a 72 h ramp keeps
    // the gradient a small lag (diffusion keeps up). Gradient is
    // the driver, not temperature alone. (A one-face planar rig was
    // measured and rejected for this test: its slow arm still sits
    // at the quasi-steady conduction gradient for hours — see the
    // ADR step-7 addendum.)
    let fast = gradient_damage(&|_| 973.15, 400_000.0, 5.0);
    let slow = gradient_damage(
        &|t| AMBIENT + (973.15 - AMBIENT) * (t / 259_200.0).min(1.0),
        600_000.0,
        60.0,
    );
    println!("gradient damage fast {fast:.5} slow {slow:.5}");
    assert!(fast > 0.0, "fast ramp exceeds the shock gradient");
    assert!(
        fast > slow,
        "gradient is the driver, not temperature alone: fast {fast:.5} > slow {slow:.5}"
    );
}

#[test]
fn bond_damage_hook_severs_scattered_bonds() {
    // The hook into ADR-0059 bond machinery: at damage 1 every
    // internal bond derives severed; at 0 none does. (Partial damage
    // severs bonds by their scatter tolerance; the accumulator that
    // feeds it is Lump/WallIsland damage, asserted above.)
    let material = mat("granite");
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: [(-0.3, 0.1), (0.0, 0.1), (0.3, 0.1)]
                .iter()
                .map(|&(z, r)| StemRing {
                    center: DVec3::new(0.0, 0.0, z),
                    radius: r,
                })
                .collect(),
            sides: STEM_SIDES,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        "granite",
        material.density,
        Some(DVec3::Z),
    );
    let intact = solid.bonds_with_law(None);
    assert!(!intact.is_empty(), "the stem carries internal bonds");
    assert!(intact.iter().all(|b| b.damage.abs() < 1e-12), "born intact");
    apply_bond_damage(&mut solid, 0.0);
    assert!(
        solid
            .bonds_with_law(None)
            .iter()
            .all(|b| b.damage.abs() < 1e-12),
        "zero damage severs nothing"
    );
    apply_bond_damage(&mut solid, 1.0);
    let severed = solid.bonds_with_law(None);
    assert!(
        severed.iter().all(|b| (b.damage - 1.0).abs() < 1e-12),
        "full damage severs every internal bond"
    );
}

#[test]
fn wall_stepping_costs_a_tick_share() {
    // §5.4 node bound: <= ~60 nodes/hearth. 30 wall solids = 60 mass
    // nodes. Worst of 5 reps of 200 steps at dt 0.1 s must sit far
    // inside the 5 ms worst-tick budget (stated share printed).
    let s = det::pow(2.0, 0.5) / 2.0;
    let walls: Vec<WallSolid> = (0..30)
        .map(|_| wall("clay_fired", s, s, 0.10, 0.0))
        .collect();
    let mut island = WallIsland::new(&walls, &build());
    assert_eq!(
        island.mass_node_count(),
        60,
        "30 solids x 2 nodes = the bound"
    );
    let mut worst_per_step_s = 0.0f64;
    for _ in 0..5 {
        let start = Instant::now();
        for _ in 0..200 {
            island.step(0.1, None);
        }
        let per = start.elapsed().as_secs_f64() / 200.0;
        worst_per_step_s = worst_per_step_s.max(per);
    }
    println!(
        "60-node wall island: worst {:.1} us/step = {:.3} % of the 5 ms tick",
        worst_per_step_s * 1e6,
        100.0 * worst_per_step_s / 0.005
    );
    assert!(
        worst_per_step_s <= 0.0005,
        "60-node island <= 0.5 ms/step worst-of-5 (not merely < the 5 ms tick): {worst_per_step_s:e} s/step"
    );
}
