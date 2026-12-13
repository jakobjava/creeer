//! The liquid pool (G3.2 S1): merging conserves elements and enthalpy, a
//! pure pool freezes and thaws back to its temperature, a made-up alloy and
//! an invented material form pools with no code change, and the phase
//! fraction rides the item codec (present at save 27, absent — all solid —
//! before it).

use super::LiquidPool;
use crate::items::{Bulk, Form, Item, Piece};
use creeer_data::Data;
use creeer_materials::MaterialTable;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::DVec3;
use std::path::{Path, PathBuf};

fn repo_path(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn table() -> MaterialTable {
    MaterialTable::reference()
}

fn row<'a>(table: &'a MaterialTable, id: &str) -> &'a creeer_materials::Material {
    table.get(id).expect("shipped row")
}

/// Relative error against `want` (0 when both vanish).
fn rel(got: f64, want: f64) -> f64 {
    if want == 0.0 {
        got.abs()
    } else {
        (got - want).abs() / want.abs()
    }
}

#[test]
fn merging_pools_conserves_elements_and_enthalpy() {
    let t = table();
    // Two pools, different temperatures and compositions.
    let mut a = LiquidPool::new(row(&t, "copper_c11000"), 1.0, 1500.0);
    let mut b = LiquidPool::new(row(&t, "tin_white"), 0.5, 600.0);
    assert_eq!(a.fraction_solid(), 0.0, "copper at 1500 K is liquid");
    assert_eq!(b.fraction_solid(), 0.0, "tin at 600 K is liquid");
    let (ha, hb) = (a.enthalpy_j(&t).unwrap(), b.enthalpy_j(&t).unwrap());
    let elems_before: Vec<(String, f64)> = [a.elements_kg(), b.elements_kg()].concat();
    a.merge(&b, &t).expect("both curves build");
    let after = a.elements_kg();
    assert_eq!(after.len(), elems_before.len());
    for (name, kg) in &elems_before {
        let got = after.iter().find(|(n, _)| n == name).unwrap().1;
        assert!(rel(got, *kg) < 1e-9, "{name}: {got} vs {kg}");
    }
    let h_after = a.enthalpy_j(&t).unwrap();
    assert!(
        rel(h_after, ha + hb) < 1e-9,
        "enthalpy {} vs {}",
        h_after,
        ha + hb
    );
    assert!((a.mass() - 1.5).abs() < 1e-15);
    // The stored phase matches the merged curve at the merged temperature.
    assert!((a.fraction_solid() - a.enthalpy_fraction_solid(&t).unwrap()).abs() < 1e-12);
    let _ = &mut b;
}

#[test]
fn bulk_merge_mass_weights_the_phase() {
    // Liquid onto solid: the mix is partly molten in mass share.
    let t = table();
    let liquid = LiquidPool::new(row(&t, "copper_c11000"), 2.0, 1500.0);
    let solid = LiquidPool::new(row(&t, "copper_c11000"), 1.0, 900.0);
    assert_eq!(liquid.fraction_solid(), 0.0);
    assert_eq!(solid.fraction_solid(), 1.0);
    let mut mixed = solid.into_bulk();
    mixed.merge(&liquid.into_bulk());
    assert!((mixed.phase_fraction_solid - 1.0 / 3.0).abs() < 1e-15);
}

#[test]
fn a_pure_pool_freezes_and_thaws_back_to_its_temperature() {
    let t = table();
    let copper = row(&t, "copper_c11000");
    let mut pool = LiquidPool::new(copper, 1.0, 1500.0);
    let h0 = pool.enthalpy_j(&t).unwrap();
    // Cool by enthalpy through the (1 K) melting spread, reading the solid
    // fraction off the curve: monotone 0 to 1, half solid at the melting
    // point 1084.6 °C = 1357.75 K (enthalpy midpoint ≈ that temperature to
    // within the spread).
    let drop = pool.enthalpy_j(&t).unwrap()
        - 1.0 * creeer_thermal::Enthalpy::new(&copper.specific_heat, copper.melting).at(1200.0);
    let steps = 40;
    let per = drop / f64::from(steps);
    let mut prev = 0.0;
    let mut half_at: Option<f64> = None;
    for _ in 0..steps {
        pool.add_enthalpy_j(&t, -per).unwrap();
        let f = pool.enthalpy_fraction_solid(&t).unwrap();
        assert!(f >= prev && (0.0..=1.0).contains(&f), "{f} after {prev}");
        assert!((pool.fraction_solid() - f).abs() < 1e-12);
        if half_at.is_none() && f >= 0.5 {
            half_at = Some(pool.temperature_k());
        }
        prev = f;
    }
    assert_eq!(
        prev,
        1.0,
        "fully solid at 1200 K (T={}, stored phase {})",
        pool.temperature_k(),
        pool.fraction_solid()
    );
    let half_t = half_at.expect("half solid somewhere");
    assert!((half_t - 1357.75).abs() < 2.0, "half solid at {half_t} K");
    // Reheat by the same enthalpy: the temperature returns. The curve's own
    // tolerance is the solver's: enthalpy lands to ~1e-12 relative, which at
    // this heat capacity is far under a millikelvin; assert 1e-3 K.
    pool.add_enthalpy_j(&t, drop).unwrap();
    let dt = (pool.temperature_k() - 1500.0).abs();
    assert!(dt < 1e-3, "round trip off by {dt} K");
    assert!(rel(pool.enthalpy_j(&t).unwrap(), h0) < 1e-9);
    assert_eq!(pool.fraction_solid(), 0.0);
}

#[test]
fn a_made_up_alloy_forms_a_pool_off_the_pure_rows() {
    // No shipped row is this mixture: 90 % copper row + 10 % tin row by mass.
    // (Zinc has species but no engineering row — no specific-heat curve to
    // weight — so the made-up alloy here is copper/tin; see AGENT_REPORT.)
    // The sharp share-weighted melt asserted below is the deliberate v1
    // simplification (lead decision, fix round 1): a bronze Sn% curve from
    // data is S6's inheritance, recorded in docs/future-improvements.md —
    // not a silent deviation, and not claimed as the real Cu–Sn interval.
    let t = table();
    let mut pool = LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 0.9),
            ("tin_white".to_owned(), 0.1),
        ],
        1400.0,
        &t,
    )
    .expect("both rows resolve");
    assert!((pool.mass() - 1.0).abs() < 1e-15);
    let elems = pool.elements_kg();
    assert!((elems[0].1 - 0.9).abs() < 1e-12 && (elems[1].1 - 0.1).abs() < 1e-12);
    let alloy = pool.alloy_enthalpy(&t).expect("the alloy curve builds");
    let (lo, hi) = alloy.melting().expect("it melts");
    // Weighted interval: both rows melt sharp, so the weighted interval is
    // sharp too, spread over the thermal model's 1 K around the weighted
    // temperature (~1272 K) as `Enthalpy` spreads every sharp melt.
    let cu = 1084.6 + 273.15;
    let sn = 231.93 + 273.15;
    let weighted = 0.9 * cu + 0.1 * sn;
    assert!((lo - (weighted - 0.5)).abs() < 1e-9, "solidus {lo}");
    assert!((hi - (weighted + 0.5)).abs() < 1e-9, "liquidus {hi}");
    // Above it: all liquid; cooled through it: all solid.
    assert_eq!(pool.fraction_solid(), 0.0);
    pool.set_temperature_k(&t, 1300.0).unwrap();
    assert_eq!(pool.fraction_solid(), 0.0);
    pool.set_temperature_k(&t, 1100.0).unwrap();
    assert_eq!(pool.fraction_solid(), 1.0);
    assert!(pool.enthalpy_j(&t).is_some());
}

#[test]
fn an_invented_material_forms_a_pool_with_no_code_change() {
    // Law 2: the invented-stone row of the law-2 test pack (it carries a
    // melting interval, 1250–1300 °C) is a pool like any shipped row.
    let data = Data::open(&repo_path("data"), &[repo_path("tests/packs/law2")])
        .expect("the invented pack opens on the base pack");
    let t = MaterialTable::from_data(&data).unwrap();
    let stone = row(&t, "invented_stone");
    assert!(stone.melting.is_some());
    let mut pool = LiquidPool::new(stone, 1.0, 1600.0);
    assert_eq!(pool.fraction_solid(), 0.0, "above its liquidus");
    assert!(pool.partly_molten());
    assert!(pool.enthalpy_j(&t).is_some());
    // Mid-interval, partly solid, off the row's own curve.
    pool.set_temperature_k(&t, 1275.0 + 273.15).unwrap();
    let f = pool.fraction_solid();
    assert!((0.0..1.0).contains(&f), "partly molten mid-interval: {f}");
    pool.set_temperature_k(&t, 300.0).unwrap();
    assert_eq!(pool.fraction_solid(), 1.0);
    assert!(!pool.partly_molten());
}

#[test]
fn a_reference_bronze_pool_carries_the_rows_wide_interval() {
    let t = table();
    let bronze = row(&t, "bronze_sn10_cast");
    let mut pool = LiquidPool::new(bronze, 2.0, 1400.0);
    assert_eq!(pool.fraction_solid(), 0.0);
    // 915 °C is mid-interval (830–1000 °C): partly solid.
    pool.set_temperature_k(&t, 915.0 + 273.15).unwrap();
    let f = pool.fraction_solid();
    assert!((0.2..0.8).contains(&f), "mushy bronze: {f}");
}

#[test]
fn phase_below_one_round_trips_the_codec_exactly() {
    let t = table();
    let bulk = {
        let mut b = Bulk::of(row(&t, "copper_c11000"), 1.25, 1357.75);
        b.phase_fraction_solid = 0.37;
        b
    };
    // Bare bulk, and nested in a container piece (the trailing field must
    // not depend on end-of-stream).
    let piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::new(0.2, 0.2, 0.2),
        },
    );
    for item in [
        Item::Bulk(bulk.clone()),
        Item::Piece(piece, vec![Item::Bulk(bulk.clone())]),
    ] {
        let mut w = Writer::new();
        w.put(&item);
        let bytes = w.finish();
        let mut r = Reader::new(&bytes);
        let back: Item = r.get().unwrap();
        r.end().unwrap();
        assert_eq!(back, item);
    }
}

#[test]
fn bytes_written_without_the_field_read_all_solid() {
    // The pre-27 bulk encoding by hand: tag, mass, composition, temperature,
    // specific heat, grain, bulk density — and nothing after.
    let mut w = Writer::new();
    w.u8(1);
    w.f64(2.5);
    w.varint(1);
    w.bytes_with_length(b"quartz");
    w.f64(0.9);
    w.f64(288.15);
    w.f64(830.0);
    w.f64(0.0005);
    w.f64(1600.0);
    let bytes = w.finish();
    let mut r = Reader::versioned(&bytes, 26);
    let Item::Bulk(b) = r.get::<Item>().unwrap() else {
        panic!("a bulk");
    };
    r.end().unwrap();
    assert_eq!(b.phase_fraction_solid, 1.0);
    assert!((b.mass - 2.5).abs() < 1e-15 && (b.temperature - 288.15).abs() < 1e-12);
    // At version 27 those bytes are short: refused, not misread.
    let mut r = Reader::versioned(&bytes, crate::save::VERSION);
    assert!(r.get::<Item>().is_err());
}

// --- Fix round 1 (REVIEW.md blockers/minors) ---

#[test]
fn merging_with_an_unresolvable_pool_still_merges() {
    let t = table();
    let mut a = LiquidPool::new(row(&t, "copper_c11000"), 1.0, 1500.0);
    // A species-named constituent: no material row resolves it, so no alloy
    // curve can be built — but pouring must still pour.
    let b = LiquidPool::from_bulk(Bulk {
        mass: 0.5,
        composition: vec![("Cu2O(cr)".to_owned(), 1.0)],
        temperature: 900.0,
        specific_heat: 500.0,
        grain: 0.0,
        bulk_density: 6000.0,
        phase_fraction_solid: 1.0,
    });
    assert!(a.merge(&b, &t).is_none(), "no curve: None, after merging");
    assert!((a.mass() - 1.5).abs() < 1e-15, "mass merged: {}", a.mass());
    let elems = a.elements_kg();
    assert!(elems.iter().any(|(n, _)| n == "copper_c11000"));
    assert!(elems.iter().any(|(n, _)| n == "Cu2O(cr)"));
}

#[test]
fn alloy_latent_is_not_renormalised_over_melting_rows() {
    let t = table();
    // 50 % copper (latent 205 kJ/kg) + 50 % spruce (never melts): the alloy's
    // latent heat per kg of alloy is 102.5 kJ/kg, not 205 (LAWS 3).
    let pool = LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 0.5),
            ("spruce_c24".to_owned(), 0.5),
        ],
        1400.0,
        &t,
    )
    .expect("both rows resolve");
    let alloy = pool.alloy_enthalpy(&t).unwrap();
    let (lo, hi) = alloy.melting().unwrap();
    let sensible = 0.5 * row(&t, "copper_c11000").specific_heat.integral(lo, hi)
        + 0.5 * row(&t, "spruce_c24").specific_heat.integral(lo, hi);
    let latent = alloy.at(hi) - alloy.at(lo) - sensible;
    assert!(rel(latent, 102_500.0) < 1e-9, "alloy latent {latent}");
    // A pure copper pool is unchanged at 205 kJ/kg.
    let pure = LiquidPool::new(row(&t, "copper_c11000"), 1.0, 1500.0);
    let alloy = pure.alloy_enthalpy(&t).unwrap();
    let (lo, hi) = alloy.melting().unwrap();
    let latent =
        alloy.at(hi) - alloy.at(lo) - row(&t, "copper_c11000").specific_heat.integral(lo, hi);
    assert!(rel(latent, 205_000.0) < 1e-9, "pure latent {latent}");
}

#[test]
fn bulk_specific_heat_is_the_sensible_heat_only() {
    let t = table();
    let copper = row(&t, "copper_c11000");
    let mushy_t = 1357.75; // pure copper's melting point, mid-spread
    let mut pool = LiquidPool::new(copper, 1.0, 1500.0);
    pool.set_temperature_k(&t, mushy_t).unwrap();
    let f = pool.fraction_solid();
    assert!((0.4..0.6).contains(&f), "mushy copper: {f}");
    // (a) The bulk's specific heat is the row's sensible heat at T, exactly
    // as Bulk::of stores it — the latent slope lives in the curve/phase.
    let of = Bulk::of(copper, 1.0, mushy_t);
    assert!(
        (pool.bulk().specific_heat - of.specific_heat).abs() < 1e-9 * of.specific_heat,
        "pool cp {} vs Bulk::of cp {}",
        pool.bulk().specific_heat,
        of.specific_heat
    );
    // (b) An ordinary bulk merge with an equal-mass sensible bulk then lands
    // on the sensible-capacity-weighted temperature, not pinned to mushy.
    let cold = Bulk::of(copper, 1.0, 1000.0);
    let want = (of.specific_heat * mushy_t + cold.specific_heat * 1000.0)
        / (of.specific_heat + cold.specific_heat);
    let mut mushy = pool.into_bulk();
    mushy.merge(&cold);
    assert!(
        rel(mushy.temperature, want) < 1e-12,
        "merged T {} vs sensible-weighted {want}",
        mushy.temperature
    );
}

#[test]
fn element_masses_reject_a_negative_constituent() {
    let t = table();
    // Positive total (1.0 kg) but one constituent is negative matter: refused.
    let pool = LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), 1.5),
            ("tin_white".to_owned(), -0.5),
        ],
        800.0,
        &t,
    );
    assert!(pool.is_none());
}

#[test]
fn an_out_of_range_phase_is_a_decode_error() {
    for phase in [1.5, -0.25] {
        let mut w = Writer::new();
        w.u8(1);
        w.f64(1.0);
        w.varint(1);
        w.bytes_with_length(b"quartz");
        w.f64(1.0);
        w.f64(288.15);
        w.f64(830.0);
        w.f64(0.0005);
        w.f64(1600.0);
        w.f64(phase);
        let bytes = w.finish();
        let mut r = Reader::versioned(&bytes, 27);
        assert!(r.get::<Item>().is_err(), "phase {phase} must refuse");
    }
}

#[test]
fn the_phase_field_is_gated_at_literal_version_27() {
    // Bytes WITH the trailing field, read at the literal version 27 (not via
    // the save::VERSION const): the phase is kept. (At VERSION = 27 this
    // passes already — the pin bites at the next version bump, when a
    // const-relative gate would silently skip the field in v27 saves.)
    let mut w = Writer::new();
    w.u8(1);
    w.f64(2.5);
    w.varint(1);
    w.bytes_with_length(b"quartz");
    w.f64(0.9);
    w.f64(288.15);
    w.f64(830.0);
    w.f64(0.0005);
    w.f64(1600.0);
    w.f64(0.37);
    let bytes = w.finish();
    let mut r = Reader::versioned(&bytes, 27);
    let Item::Bulk(b) = r.get::<Item>().unwrap() else {
        panic!("a bulk");
    };
    r.end().unwrap();
    assert_eq!(b.phase_fraction_solid, 0.37);
    // The same field written by today's encoder, read at literal 26, is not
    // consumed (the pre-27 layout ends at bulk_density).
    let mut r = Reader::versioned(&bytes, 26);
    let Item::Bulk(b) = r.get::<Item>().unwrap() else {
        panic!("a bulk");
    };
    assert_eq!(b.phase_fraction_solid, 1.0);
    assert!(
        r.end().is_err(),
        "the v27 field is left unread at version 26"
    );
}
