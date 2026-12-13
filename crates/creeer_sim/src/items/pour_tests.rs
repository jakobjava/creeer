//! The lumped drain (G3.2 S5): Torricelli steps, a full drain against
//! the integrated falling-head time, mass/enthalpy closure, the
//! retained tail, the gas lock, and an invented material filling a real
//! subtracted cavity with no code change (LAWS 2).

use super::{DrainParams, drain};
use crate::items::Bulk;
use crate::items::pool::LiquidPool;
use crate::solid::{FaceSurface, SolidBase, SolidBody, cavity_is_open, shapes::cell_prism};
use creeer_data::Data;
use creeer_materials::{Material, MaterialTable};
use creeer_math::glam::DVec3;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

fn repo_path(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}
fn table() -> MaterialTable {
    MaterialTable::reference()
}
fn row<'a>(table: &'a MaterialTable, id: &str) -> &'a Material {
    table.get(id).expect("shipped row")
}
fn rel(got: f64, want: f64) -> f64 {
    if want == 0.0 {
        got.abs()
    } else {
        (got - want).abs() / want.abs()
    }
}
fn kg_of(pool: &LiquidPool, name: &str) -> f64 {
    pool.elements_kg()
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, kg)| *kg)
}

/// An 8 mm lip at the research/C_d band (research §1.8), 0.3 m head,
/// generous vented capacity, the v1 tails at their brief values.
fn params() -> DrainParams {
    DrainParams {
        discharge: 0.8,
        lip_area_m2: PI * 0.004 * 0.004,
        gravity_m_s2: 9.80665,
        head_m: 0.3,
        dt_s: 0.05,
        capacity_m3: 1.0,
        vented: true,
        sealed_fill_fraction: 0.9,
        retained_fraction: 0.10,
    }
}

fn empty_mould(table: &MaterialTable) -> LiquidPool {
    LiquidPool::new(row(table, "bronze_sn10_cast"), 0.0, 300.0)
}

#[test]
fn below_spill_moves_nothing_bit_for_bit() {
    let t = table();
    let mut source = LiquidPool::new(row(&t, "bronze_sn10_cast"), 1.0, 1400.0);
    let mut mould = empty_mould(&t);
    let (source_before, mould_before) = (source.clone(), mould.clone());
    let mut p = params();
    p.head_m = 0.0;
    assert_eq!(drain(&mut source, &mut mould, &t, &p), 0.0);
    assert_eq!(source, source_before);
    assert_eq!(mould, mould_before);
    // Invalid rule data refuses the step whole, likewise untouched.
    p.head_m = 0.3;
    p.sealed_fill_fraction = 1.5;
    assert_eq!(drain(&mut source, &mut mould, &t, &p), 0.0);
    assert_eq!(source, source_before);
}

#[test]
fn a_fixed_head_step_is_the_torricelli_value() {
    let t = table();
    let bronze = row(&t, "bronze_sn10_cast");
    assert_eq!(bronze.density, 8750.0, "rho from the row (S0)");
    let mut source = LiquidPool::new(bronze, 2.0, 1400.0);
    let mut mould = empty_mould(&t);
    let mut p = params();
    p.dt_s = 0.1;
    let moved = drain(&mut source, &mut mould, &t, &p);
    // m_dot = rho C_d A sqrt(2 g h); one 0.1 s step at rho = 8750 kg/m^3.
    let want =
        8750.0 * p.discharge * p.lip_area_m2 * (2.0 * p.gravity_m_s2 * p.head_m).sqrt() * p.dt_s;
    let err = rel(moved, want);
    eprintln!("fixed head: moved {moved} kg vs Torricelli {want} (rel {err:e})");
    assert!(err < 1e-12, "{moved} vs {want}");
    assert!((mould.mass() - moved).abs() < 1e-15);
    assert!((source.mass() - (2.0 - moved)).abs() < 1e-15);
}

#[test]
fn a_full_drain_matches_the_integrated_shrinking_head() {
    let t = table();
    let mut source = LiquidPool::new(row(&t, "bronze_sn10_cast"), 0.5, 1400.0);
    let mut mould = empty_mould(&t);
    // The pot as a constant-section vessel: 0.5 kg of bronze (rho 8750)
    // standing 0.3 m deep over the lip, so head = depth and shrinks as
    // the mass leaves:  dh/dt = -(C_d A_lip / A_pot) sqrt(2 g h).
    // sqrt(h) falls linearly, hence the emptying time
    //   t = 2 sqrt(h0) / ((C_d A_lip / A_pot) sqrt(2 g))  ≈ 1.17 s
    // at these numbers — derived here, not fitted (the research §1.8
    // 2–5 s practice band is a hand-held pour at 0.5 m head; see the
    // ADR's Measured and rejected for the comparison). The explicit
    // steps read the head at each step's start, so the measured time
    // sits slightly under the analytic one.
    let rho = 8750.0;
    let pot_area = (0.5 / rho) / 0.3;
    let mut p = params();
    p.dt_s = 0.002;
    let mut steps = 0u32;
    while source.mass() > 1e-15 && steps < 20_000 {
        p.head_m = source.mass() / (rho * pot_area);
        let moved = drain(&mut source, &mut mould, &t, &p);
        assert!(moved > 0.0, "still draining at step {steps}");
        steps += 1;
    }
    assert!(source.mass() <= 1e-15, "emptied: {}", source.mass());
    let measured = f64::from(steps) * p.dt_s;
    let analytic = 2.0 * 0.3f64.sqrt()
        / ((p.discharge * p.lip_area_m2 / pot_area) * (2.0 * p.gravity_m_s2).sqrt());
    let err = rel(measured, analytic);
    eprintln!(
        "shrinking head: emptied in {measured:.3} s vs integrated {analytic:.3} s (rel {err:e}, {steps} steps)"
    );
    assert!(err < 0.03, "{measured} vs {analytic}");
    assert!((1.0..1.35).contains(&measured), "derived band: {measured}");
    assert!((mould.mass() - 0.5).abs() < 1e-12);
}

#[test]
fn mass_and_enthalpy_close_over_a_partial_drain() {
    let t = table();
    let bronze = row(&t, "bronze_sn10_cast");
    let mut source = LiquidPool::new(bronze, 2.0, 1400.0);
    let mut mould = LiquidPool::new(bronze, 0.5, 1200.0);
    let mass_before = source.mass() + mould.mass();
    let joules_before = source.enthalpy_j(&t).unwrap() + mould.enthalpy_j(&t).unwrap();
    let moved = drain(&mut source, &mut mould, &t, &params());
    assert!(moved > 0.0 && moved < 2.0);
    let mass_after = source.mass() + mould.mass();
    let joules_after = source.enthalpy_j(&t).unwrap() + mould.enthalpy_j(&t).unwrap();
    let (mass_err, joule_err) = (
        rel(mass_after, mass_before),
        rel(joules_after, joules_before),
    );
    eprintln!(
        "partial drain: mass rel {mass_err:e}, enthalpy rel {joule_err:e} (joules {joules_after} vs {joules_before})"
    );
    assert!(mass_err < 1e-9, "mass {mass_err:e}");
    assert!(joule_err < 1e-9, "enthalpy {joule_err:e}");
}

#[test]
fn the_retained_tail_holds_never_melting_matter_until_the_metal_is_low() {
    // Accepted reading (track-lead decision, fix round 1, 2026-12-13): the
    // retained tail is measured on the pool's *melting content* — slag
    // transfers once melting matter is at most the retained fraction of
    // the *current* pool. The brief's literal "last 10 % of the pour's
    // starting mass" deadlocks a slag-heavy pool and would need stored
    // initial-mass bookkeeping; the stateless reading here is the
    // accepted v1 rule (ADR-0056 addendum, S5).
    let t = table();
    assert!(
        row(&t, "spruce_c24").melting.is_none(),
        "the retained constituent"
    );
    assert!(row(&t, "copper_c11000").melting.is_some());
    let mut source = LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 0.5),
            ("spruce_c24".to_owned(), 0.5),
        ],
        1500.0,
        &t,
    )
    .unwrap();
    let mut mould = empty_mould(&t);
    let p = params();
    let joules_before = source.enthalpy_j(&t).unwrap();
    // Phase 1: metal above its retained tail (10 % of the pool) — the
    // never-melting half does not move at all.
    let mut guard = 0;
    while kg_of(&source, "copper_c11000") > 0.10 * source.mass() {
        let moved = drain(&mut source, &mut mould, &t, &p);
        assert!(moved > 0.0);
        assert!(
            rel(kg_of(&source, "spruce_c24"), 0.5) < 1e-12,
            "retained while metal high: spruce {}",
            kg_of(&source, "spruce_c24")
        );
        assert_eq!(kg_of(&mould, "spruce_c24"), 0.0);
        guard += 1;
        assert!(guard < 10_000);
    }
    // Phase 2: the metal is into its last tenth of the pool — the
    // retained half now drains with the rest, first moving exactly when
    // the melting content (read before that step) is at the tail.
    let mut first_slag_step = None;
    guard = 0;
    while source.mass() > 1e-15 {
        let (metal_before, mass_before, slag_in_mould) = (
            kg_of(&source, "copper_c11000"),
            source.mass(),
            kg_of(&mould, "spruce_c24"),
        );
        let moved = drain(&mut source, &mut mould, &t, &p);
        assert!(
            moved > 0.0,
            "phase 2 keeps draining ({} kg left)",
            source.mass()
        );
        if slag_in_mould == 0.0 && kg_of(&mould, "spruce_c24") > 0.0 {
            first_slag_step = Some((metal_before, mass_before));
        }
        guard += 1;
        assert!(guard < 10_000);
    }
    let (metal_then, mass_then) = first_slag_step.expect("the retained half drains in the end");
    assert!(
        metal_then <= 0.10 * mass_then + 1e-12,
        "slag first moved with metal {metal_then} of pool {mass_then}"
    );
    assert!(rel(kg_of(&mould, "copper_c11000"), 0.5) < 1e-9);
    assert!(rel(kg_of(&mould, "spruce_c24"), 0.5) < 1e-9);
    assert!((mould.mass() - 1.0).abs() < 1e-12);
    // The skewed split closes too: mass and enthalpy against the
    // untouched pool's books (both pools above the liquidus throughout).
    let joules_after = source.enthalpy_j(&t).unwrap_or(0.0) + mould.enthalpy_j(&t).unwrap();
    let joule_err = rel(joules_after, joules_before);
    eprintln!("retained tail: enthalpy rel {joule_err:e} over the full drain");
    assert!(joule_err < 1e-9, "enthalpy {joule_err:e}");
}

#[test]
fn a_sealed_cavity_refuses_past_its_fill_fraction_but_a_vented_one_fills() {
    let t = table();
    let bronze = row(&t, "bronze_sn10_cast");
    // Sealed: 100 cm^3 cavity at the 0.9 fill fraction of bronze
    // (8750 kg/m^3) accepts 0.7875 kg, then zero, however long poured.
    let mut source = LiquidPool::new(bronze, 2.0, 1400.0);
    let mut mould = empty_mould(&t);
    let mut p = params();
    p.capacity_m3 = 1e-4;
    p.vented = false;
    let mut guard = 0;
    while drain(&mut source, &mut mould, &t, &p) > 0.0 {
        guard += 1;
        assert!(guard < 10_000);
    }
    let sealed_kg = 0.9 * 1e-4 * 8750.0;
    let err = rel(mould.mass(), sealed_kg);
    eprintln!(
        "gas lock sealed: filled {} kg vs {sealed_kg} (rel {err:e})",
        mould.mass()
    );
    assert!(err < 1e-9, "{err:e}");
    let (source_now, mould_now) = (source.clone(), mould.clone());
    assert_eq!(drain(&mut source, &mut mould, &t, &p), 0.0);
    assert_eq!(source, source_now);
    assert_eq!(mould, mould_now);
    // Vented: the same cavity fills to its full volume.
    let mut source = LiquidPool::new(bronze, 2.0, 1400.0);
    let mut mould = empty_mould(&t);
    p.vented = true;
    guard = 0;
    while drain(&mut source, &mut mould, &t, &p) > 0.0 {
        guard += 1;
        assert!(guard < 10_000);
    }
    let full_kg = 1e-4 * 8750.0;
    assert!(
        rel(mould.mass(), full_kg) < 1e-9,
        "vented filled {} vs {full_kg}",
        mould.mass()
    );
    assert!((source.mass() + mould.mass() - 2.0).abs() < 1e-12);
}

#[test]
fn an_invented_material_fills_a_subtracted_cavity_with_no_code_change() {
    // LAWS 2 (S1 precedent): the law-2 pack's invented stone (density
    // 2750 kg/m^3, melts 1250–1300 °C) is poured by the same drain into
    // a cavity cut by the same subtraction — no name is read anywhere.
    let data = Data::open(&repo_path("data"), &[repo_path("tests/packs/law2")])
        .expect("the invented pack opens on the base pack");
    let t = MaterialTable::from_data(&data).unwrap();
    let stone = row(&t, "invented_stone");
    assert_eq!(stone.density, 2750.0);
    let mut host = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.12, 0.06),
            surface: FaceSurface::Natural,
        },
        "fired_clay",
        1900.0,
        None,
    );
    let pattern = cell_prism(
        DVec3::new(0.02, -0.01, 0.0),
        0.04,
        0.03,
        6,
        FaceSurface::Natural,
    )
    .unwrap();
    let (holed, removed_kg) =
        host.subtract_cells(std::slice::from_ref(&pattern), FaceSurface::Natural);
    host = holed;
    let cavity_m3 = removed_kg / 1900.0;
    assert!(cavity_m3 > 0.0);
    let mut source = LiquidPool::new(stone, 1.0, 1600.0);
    assert_eq!(
        source.fraction_solid(),
        0.0,
        "invented stone molten at 1600 K"
    );
    let mut mould = LiquidPool::from_bulk(Bulk::of(stone, 0.0, 300.0));
    let mut p = params();
    p.capacity_m3 = cavity_m3;
    let mut guard = 0;
    while drain(&mut source, &mut mould, &t, &p) > 0.0 {
        guard += 1;
        assert!(guard < 10_000);
    }
    let want = cavity_m3 * stone.density;
    let err = rel(mould.mass(), want);
    eprintln!(
        "invented fill: {} kg vs cavity at row density {want} (rel {err:e})",
        mould.mass()
    );
    assert!(err < 1e-9, "{err:e}");
    assert!(
        (source.mass() + mould.mass() - 1.0).abs() < 1e-12,
        "mass closes"
    );
    assert_eq!(kg_of(&mould, "invented_stone"), mould.mass());
    let _ = host.volume();
}

// --- Fix round 1 (REVIEW.md blockers/minors) ---

#[test]
fn a_fully_solid_pool_drains_nothing() {
    let t = table();
    // REVIEW item 1: a cold, fully solid pool is not a liquid and must
    // not drain — the phase fraction is the pool's own stored state.
    let mut source = LiquidPool::new(row(&t, "bronze_sn10_cast"), 1.0, 300.0);
    assert_eq!(source.fraction_solid(), 1.0, "cold bronze is all solid");
    assert!(!source.partly_molten());
    let mut mould = empty_mould(&t);
    let (source_before, mould_before) = (source.clone(), mould.clone());
    assert_eq!(drain(&mut source, &mut mould, &t, &params()), 0.0);
    assert_eq!(source, source_before);
    assert_eq!(mould, mould_before);
    // Partly molten (mid-interval mush) still drains: the refusal is
    // phase = 1 all-solid only, not "not fully liquid".
    let mut mushy = LiquidPool::new(row(&t, "bronze_sn10_cast"), 1.0, 1400.0);
    mushy.set_temperature_k(&t, 915.0 + 273.15).unwrap();
    let f = mushy.fraction_solid();
    assert!((0.0..1.0).contains(&f), "mushy bronze: {f}");
    let mut mould2 = empty_mould(&t);
    assert!(drain(&mut mushy, &mut mould2, &t, &params()) > 0.0);
}

#[test]
fn the_remainder_rereads_its_curve_after_a_skewed_step() {
    let t = table();
    // REVIEW item 2: one skewed (retained-tail) step moves all the
    // copper and none of the never-melting spruce; the remainder is
    // then pure spruce, whose sensible heat and phase must read off
    // *its* alloy curve — not the source pool's old 50/50 values.
    let mut source = LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 0.5),
            ("spruce_c24".to_owned(), 0.5),
        ],
        1500.0,
        &t,
    )
    .unwrap();
    let joules_before = source.enthalpy_j(&t).unwrap();
    let mut mould = empty_mould(&t);
    let mut p = params();
    p.dt_s = 10.0;
    let moved = drain(&mut source, &mut mould, &t, &p);
    assert!(rel(moved, 0.5) < 1e-9, "all copper in one step: {moved}");
    assert!((kg_of(&source, "spruce_c24") - 0.5).abs() < 1e-12);
    assert_eq!(kg_of(&source, "copper_c11000"), 0.0);
    let alloy = source.alloy_enthalpy(&t).expect("spruce row resolves");
    let want_cp = alloy.sensible_specific_heat(source.temperature_k());
    let want_phase = alloy.fraction_solid(alloy.at(source.temperature_k()));
    let (got_cp, got_phase) = (source.bulk().specific_heat, source.fraction_solid());
    eprintln!(
        "remainder sync: cp {got_cp} vs curve {want_cp}; phase {got_phase} vs curve {want_phase}"
    );
    assert!(
        rel(got_cp, want_cp) < 1e-9,
        "remainder cp {got_cp} vs its alloy curve {want_cp}"
    );
    assert!(
        (got_phase - want_phase).abs() < 1e-12,
        "remainder phase {got_phase} vs its alloy curve {want_phase}"
    );
    // Mass and enthalpy still close over the skewed step.
    assert!((source.mass() + mould.mass() - 1.0).abs() < 1e-12);
    let joules_after = source.enthalpy_j(&t).unwrap() + mould.enthalpy_j(&t).unwrap();
    assert!(
        rel(joules_after, joules_before) < 1e-9,
        "enthalpy {} vs {joules_before}",
        joules_after
    );
}

#[test]
fn geometry_decides_the_gas_lock_end_to_end() {
    // REVIEW item 5: real subtracted geometry drives the fill limit —
    // an enclosed cavity (sealed) refuses past the sealed fraction,
    // a surface-reaching one (here flush with the top face, fix-round
    // item 4) fills to its full volume. Invented stone throughout.
    let data = Data::open(&repo_path("data"), &[repo_path("tests/packs/law2")])
        .expect("the invented pack opens on the base pack");
    let t = MaterialTable::from_data(&data).unwrap();
    let stone = row(&t, "invented_stone");
    let host = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.12, 0.06),
            surface: FaceSurface::Natural,
        },
        "fired_clay",
        1900.0,
        None,
    );
    let fill_until_refused = |host: &SolidBody,
                              pattern: &crate::solid::ConvexCell,
                              sealed_fraction: f64|
     -> (f64, f64) {
        let vented = cavity_is_open(host, std::slice::from_ref(pattern));
        let (_, removed_kg) =
            host.subtract_cells(std::slice::from_ref(pattern), FaceSurface::Natural);
        let cavity_m3 = removed_kg / 1900.0;
        let mut source = LiquidPool::new(stone, 1.0, 1600.0);
        let mut mould = LiquidPool::from_bulk(Bulk::of(stone, 0.0, 300.0));
        let mut p = params();
        p.capacity_m3 = cavity_m3;
        p.vented = vented;
        p.sealed_fill_fraction = sealed_fraction;
        let mut guard = 0;
        while drain(&mut source, &mut mould, &t, &p) > 0.0 {
            guard += 1;
            assert!(guard < 10_000);
        }
        assert_eq!(
            drain(&mut source, &mut mould, &t, &p),
            0.0,
            "refuses at capacity"
        );
        (mould.mass(), cavity_m3 * stone.density)
    };
    // Enclosed pattern: sealed, stops at the fraction.
    let enclosed = cell_prism(
        DVec3::new(0.02, -0.01, 0.0),
        0.04,
        0.03,
        6,
        FaceSurface::Natural,
    )
    .unwrap();
    assert!(!cavity_is_open(&host, std::slice::from_ref(&enclosed)));
    let (got, full) = fill_until_refused(&host, &enclosed, 0.85);
    let err = rel(got, 0.85 * full);
    eprintln!("e2e sealed: {got} kg vs 0.85 x full {full} (rel {err:e})");
    assert!(err < 1e-9, "{err:e}");
    // Flush pattern (top cap on the host's top face, z = 0.06): open,
    // fills to the full cavity volume despite the sealed fraction.
    let flush = cell_prism(
        DVec3::new(0.0, 0.0, 0.04),
        0.04,
        0.04,
        6,
        FaceSurface::Natural,
    )
    .unwrap();
    assert!(
        cavity_is_open(&host, std::slice::from_ref(&flush)),
        "a cap flush with the surface is open"
    );
    let (got, full) = fill_until_refused(&host, &flush, 0.85);
    let err = rel(got, full);
    eprintln!("e2e flush/vented: {got} kg vs full {full} (rel {err:e})");
    assert!(err < 1e-9, "{err:e}");
}
