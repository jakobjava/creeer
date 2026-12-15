//! Fix round 1 for the lumped drain (REVIEW.md 2026-12-13 items 1, 2, 4, 5):
//! a fully solid pool refuses to drain, the skewed-split remainder
//! re-reads its alloy curve, and real subtracted geometry (enclosed vs
//! flush pattern) decides the gas-lock fill limit end to end. Split from
//! `pour_tests.rs` for the 400-line limit; helpers mirror that file's.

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
