//! G3.2 step 7 (research 2.4/2.8.2/5.4/8 step 7): kiln wall solids as
//! thermal nodes, the hollow-piece crucible link, and refractory
//! damage hooks. Rig numbers are stated per test; expected values come
//! from the pack rows and the 2.4 conduction table, never fitted here.

use crate::enclosure::{Crucible, CrucibleSpec, WallBuild, WallIsland, WallSolid, wall_face_area_m2};
use crate::fuel_tests::mat;
use crate::heat_state::{Lump, SolidHeat, apply_bond_damage};
use crate::items::{Form, Piece};
use crate::solid::{FaceSurface, SolidBase, SolidBody, StemRing, STEM_SIDES};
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

/// Steady wall loss (W) of one slab in a 900 K cavity-to-ambient rig:
/// inner/outer node temps and network ledger at the end.
fn steady_loss(id: &str, hz: f64) -> (f64, f64, f64, f64) {
    let s = det::sqrt(2.0) / 2.0; // face (2s)^2 = 2 m2
    let w = wall(id, s, s, hz, 0.0);
    assert!(
        (wall_face_area_m2(&w.solid) - 2.0).abs() < 1e-9,
        "rig face is 2 m2 (measured {})",
        wall_face_area_m2(&w.solid)
    );
    let mut island = WallIsland::new(std::slice::from_ref(&w), &build());
    let dt = 20.0;
    let window_steps = 1200usize;
    let total_steps = 12000usize;
    for _ in 0..total_steps - window_steps {
        island.step(dt, None);
    }
    let (_, diss0, _, _) = island.network().ledger().totals();
    let stored0 = island.stored_joules();
    for _ in 0..window_steps {
        island.step(dt, None);
    }
    let (_, diss1, _, _) = island.network().ledger().totals();
    let window_s = dt * window_steps as f64;
    let q = (diss1 - diss0) / window_s;
    let drift = (island.stored_joules() - stored0).abs() / window_s;
    assert!(
        drift < 0.01 * q.max(1.0),
        "steady: stored drift {drift:.2} W/s vs loss {q:.0} W"
    );
    let imbalance = island
        .network()
        .ledger()
        .relative_imbalance(island.stored_joules());
    (q, island.inner_k(0), island.outer_k(0), imbalance)
}

#[test]
fn wall_loss_steady_state_matches_section_2_4() {
    // 2.4 table: clay brick k 0.8, L 0.20, A 2 m2, dT 900 K -> 7.2 kW;
    // granite k 2.5 nominal, L 0.30 -> 15.0 kW. The granite row's own
    // k(T) falls 2.9 -> 1.9 W/(m K) by 600 C, so its formula value at
    // the measured wall mean temperature is asserted alongside the
    // table band (both stated; see ADR-0065 step-7 addendum).
    let s = det::sqrt(2.0) / 2.0;
    let (qc, ic, oc, imb_c) = steady_loss("clay_fired", 0.10);
    let (qg, ig, og, imb_g) = steady_loss("granite", 0.15);
    let k_clay = mat("clay_fired").conductivity.at(0.5 * (ic + oc));
    let k_gran = mat("granite").conductivity.at(0.5 * (ig + og));
    let formula_c = k_clay * 2.0 * (ic - oc) / 0.20;
    let formula_g = k_gran * 2.0 * (ig - og) / 0.30;
    println!(
        "clay: Q {qc:.0} W (table 7200), formula {formula_c:.0} W, inner {:.0} C outer {:.0} C, k {k_clay:.2}",
        ic - 273.15,
        oc - 273.15
    );
    println!(
        "granite: Q {qg:.0} W (table 15000), formula {formula_g:.0} W, inner {:.0} C outer {:.0} C, k {k_gran:.2}",
        ig - 273.15,
        og - 273.15
    );
    assert!(imb_c.abs() < 1e-9 && imb_g.abs() < 1e-9, "heat ledgers close");
    assert!(
        (qc - formula_c).abs() <= 0.25 * formula_c,
        "clay steady loss {qc:.0} W vs kA dT/L {formula_c:.0} W"
    );
    assert!(
        (qg - formula_g).abs() <= 0.25 * formula_g,
        "granite steady loss {qg:.0} W vs kA dT/L {formula_g:.0} W"
    );
    assert!(
        (5400.0..=9000.0).contains(&qc),
        "clay within 25% of the 7.2 kW table value: {qc:.0} W"
    );
    assert!(
        qg > 1.4 * qc,
        "stone loses measurably more than clay at the same rig: {qg:.0} vs {qc:.0} W"
    );
    let _ = s;
}

#[test]
fn crucible_inner_reaches_window_after_outer() {
    // Step-3 hearth rig variant (probe-measured, ADR step-7): 20x50 g
    // born-char lumps on a Ø0.10 m bed (cross-section 7.85e-3 m2) at
    // 300 L/min bellows-class blast peaks at 1244 C bed mean — the
    // buried-crucible core of research 2.2 (1100-1300 C). Jet: 300
    // L/min through a Ø20 mm nozzle = 15.9 m/s. Cavity radiation
    // contents area = the bed lumps' total surface (20 x 4 pi r^2,
    // r the 50 g equivalent sphere at 160 kg/m3), emissivity the
    // charcoal row's 0.95. Crucible: hollow clay_fired block piece
    // 0.14 x 0.14 x 0.20 m, 20 mm wall (Piece::inside geometry),
    // charge 1 kg copper_c11000 (enthalpy curve only; no melt here).
    use crate::fuel::{FuelLump, equiv_radius};
    use crate::hearth::{Hearth, HearthConfig, HearthLump};
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    let heat = SolidHeat {
        surface_k: 950.0,
        core_k: 950.0,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, material.density);
    let top = std::f64::consts::PI * 0.05 * 0.05;
    let lumps: Vec<HearthLump> = (0..20)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, &material, radius),
            radiation_area_m2: top / 20.0,
            velocity_scale: 1.0,
            radius_m: radius,
        })
        .collect();
    let cfg = HearthConfig {
        volume_m3: 0.02,
        ambient_k: AMBIENT,
        pressure_pa: PRESSURE,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: top,
        wall_conductance_w_per_k: 1.0,
    };
    let mut hearth = Hearth::new(cfg, lumps, reaction, material.emissivity);
    let piece = Piece {
        material: "clay_fired".to_owned(),
        density: mat("clay_fired").density,
        form: Form::Block {
            size: DVec3::new(0.14, 0.14, 0.20),
        },
        wall: 0.02,
        wear: 0.0,
        edge: None,
        working: None,
    };
    let bed_area = 20.0 * 4.0 * std::f64::consts::PI * radius * radius;
    let mut crucible = Crucible::new(&CrucibleSpec {
        piece,
        material: mat("clay_fired"),
        charge_mass_kg: 1.0,
        charge_material: mat("copper_c11000"),
        cavity_area_m2: bed_area,
        cavity_emissivity: material.emissivity,
        jet_speed_m_s: 0.005 / (std::f64::consts::PI * 0.01 * 0.01),
        pressure_pa: PRESSURE,
        gravity: 9.81,
        initial_k: AMBIENT,
    });
    let q_air = 300.0e-3 / 60.0;
    let (mut outer_t, mut inner_t, mut peak_bed, mut deducted) = (None, None, 0.0f64, 0.0f64);
    let stored0 = crucible.stored_joules();
    let dt = 0.1;
    for step in 0..36000usize {
        let t = step as f64 * dt;
        let cav = hearth.bed_temperature_k();
        let gas = hearth.gas.temperature_k;
        peak_bed = peak_bed.max(cav);
        let before = crucible.stored_joules();
        crucible.step(dt, cav, gas);
        let delta = crucible.stored_joules() - before;
        deducted += delta;
        for h in &mut hearth.lumps {
            h.lump.add_sensible_j(-delta / 20.0);
        }
        hearth.step(dt, q_air);
        if outer_t.is_none() && crucible.outer_k() >= 1150.0 + 273.15 {
            outer_t = Some(t);
        }
        if inner_t.is_none() && crucible.inner_k() >= 1050.0 + 273.15 {
            inner_t = Some(t);
        }
        if outer_t.is_some() && inner_t.is_some() {
            break;
        }
    }
    println!(
        "bed peak {:.0} C; outer 1150 C at {:?} s, inner 1050 C at {:?} s; outer now {:.0} C inner {:.0} C",
        peak_bed - 273.15,
        outer_t,
        inner_t,
        crucible.outer_k() - 273.15,
        crucible.inner_k() - 273.15
    );
    assert!(
        peak_bed >= 1200.0 + 273.15,
        "rig precondition: bed core enters the 2.2 band (peak {peak_bed:.0} K)"
    );
    assert!(
        outer_t.is_some(),
        "outer node reaches 1150 C in the run (now {:.0} C)",
        crucible.outer_k() - 273.15
    );
    assert!(
        inner_t.is_some(),
        "inner node reaches 1050 C while outer is past 1150 C (inner now {:.0} C)",
        crucible.inner_k() - 273.15
    );
    assert!(
        outer_t <= inner_t,
        "the charge lags its wall: outer {:?} <= inner {:?}",
        outer_t,
        inner_t
    );
    let imbalance = crucible
        .network()
        .ledger()
        .relative_imbalance(crucible.stored_joules());
    assert!(imbalance.abs() < 1e-9, "crucible link ledger closes: {imbalance:e}");
    let stored_delta = crucible.stored_joules() - stored0;
    assert!(
        (deducted - stored_delta).abs() <= 1e-6 * stored_delta.abs().max(1.0),
        "bed deductions {deducted:.1} J = crucible stored gain {stored_delta:.1} J"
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
    println!("granite cycles {cycles_g} inversion damage {dmg_g:.4}; clay cycles {cycles_c} damage {dmg_c:.4}");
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

fn gradient_damage(cavity_of: &dyn Fn(f64) -> f64, max_s: f64, dt: f64) -> f64 {
    let s = det::sqrt(2.0) / 2.0;
    let w = wall("clay_fired", s, s, 0.10, 0.0);
    let mut b = build();
    b.cavity_k = Some(AMBIENT);
    let mut island = WallIsland::new(std::slice::from_ref(&w), &b);
    let mut t = 0.0;
    while t < max_s {
        let cav = cavity_of(t);
        island.step(dt, Some(cav));
        t += dt;
        if island.inner_k(0) >= 1400.0 {
            break;
        }
    }
    assert!(
        island.inner_k(0) >= 1400.0,
        "wall reaches the stated peak inner temperature ({:.0} K)",
        island.inner_k(0)
    );
    island.damage_gradient(0)
}

#[test]
fn gradient_shock_damages_fast_ramp_more_than_slow() {
    // Same clay wall, same peak inner temperature (1400 K): a cavity
    // stepped straight to 1473 K drives a hot-face/cold-face gradient
    // past the row shock_gradient (350 K); the same peak reached over
    // a 72 h ramp keeps the gradient under it (diffusion keeps up).
    let fast = gradient_damage(&|_| 1473.15, 200_000.0, 20.0);
    let slow = gradient_damage(
        &|t| AMBIENT + (1473.15 - AMBIENT) * (t / 259_200.0).min(1.0),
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
    assert!(intact.iter().all(|b| b.damage == 0.0), "born intact");
    apply_bond_damage(&mut solid, 0.0);
    assert!(
        solid.bonds_with_law(None).iter().all(|b| b.damage == 0.0),
        "zero damage severs nothing"
    );
    apply_bond_damage(&mut solid, 1.0);
    let severed = solid.bonds_with_law(None);
    assert!(
        severed.iter().all(|b| b.damage == 1.0),
        "full damage severs every internal bond"
    );
}

#[test]
fn wall_stepping_costs_a_tick_share() {
    // §5.4 node bound: <= ~60 nodes/hearth. 30 wall solids = 60 mass
    // nodes. Worst of 5 reps of 200 steps at dt 0.1 s must sit far
    // inside the 5 ms worst-tick budget (stated share printed).
    let s = det::sqrt(2.0) / 2.0;
    let walls: Vec<WallSolid> = (0..30)
        .map(|_| wall("clay_fired", s, s, 0.10, 0.0))
        .collect();
    let mut island = WallIsland::new(&walls, &build());
    assert_eq!(island.mass_node_count(), 60, "30 solids x 2 nodes = the bound");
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
        worst_per_step_s < 0.005,
        "wall stepping inside one worst tick: {worst_per_step_s:e} s/step"
    );
}
