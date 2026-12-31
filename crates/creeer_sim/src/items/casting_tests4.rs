//! Round-1 fix tests part 2 (items 7-9): one-shot finish, the mould-hot
//! floor clamp, and merge_pour's zero-mass contract. Split from
//! casting_tests3 for the 400-line limit; helpers duplicated as in the
//! sibling test files.

use super::super::pool::LiquidPool;
use super::{CastingNode, effusivity_of, hot_vessel_loss_w, merge_pour};
use crate::items::kit::Densities;
use crate::solid::FaceSurface;
use crate::solid::shapes;
use creeer_data::Data;
use creeer_math::glam::DVec3;

fn densities() -> Densities {
    Densities::from_data(&Data::base()).expect("base pack loads")
}

fn bronze_pool(
    mass: f64,
    temperature_k: f64,
    cu: f64,
    table: &creeer_materials::MaterialTable,
) -> LiquidPool {
    LiquidPool::from_element_masses(
        &[
            ("copper_c11000".to_owned(), cu * mass),
            ("tin_white".to_owned(), (1.0 - cu) * mass),
        ],
        temperature_k,
        table,
    )
    .expect("the pool forms")
}

fn freeze(
    node: &mut CastingNode,
    table: &creeer_materials::MaterialTable,
    alloys: &creeer_materials::alloy::AlloyTable,
    max_steps: usize,
) {
    for _ in 0..max_steps {
        if node.step(0.1, table, alloys).frozen {
            return;
        }
    }
    panic!("the pool did not freeze in {max_steps} steps");
}

fn sand_effusivity(d: &Densities) -> f64 {
    effusivity_of(d.material("fired_clay").expect("fired clay row"), 293.15)
}

/// Item 7: finish() is one-shot — a second call books nothing (no second
/// birth, no second riser feed); the pool and riser masses are untouched.
#[test]
fn finish_is_one_shot() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let cell = shapes::cell_box(
        DVec3::ZERO,
        DVec3::new(0.03, 0.03, 0.003),
        FaceSurface::Natural,
    )
    .expect("plate cell");
    let volume = cell.volume;
    let area = 2.0 * (0.06 * 0.06 + 0.06 * 0.006 + 0.06 * 0.006);
    let sound = alloys
        .sound_density(&[
            ("copper_c11000".to_owned(), 0.9),
            ("tin_white".to_owned(), 0.1),
        ])
        .unwrap();
    let mut node = CastingNode::new(
        bronze_pool(0.9 * sound * volume, 1350.0, 0.9, table),
        area,
        sand_effusivity(&d),
        293.15,
        table,
        &alloys,
    )
    .unwrap();
    node.set_riser(bronze_pool(0.05, 1350.0, 0.9, table), 0.02);
    freeze(&mut node, table, &alloys, 5000);
    let (_solid, book) = node
        .finish(&[cell], volume, table, &alloys)
        .expect("first finish");
    let (pool_after, riser_after) = (node.pool().mass(), node.riser_mass_kg());
    assert!(book.fed_kg > 0.0, "the riser fed the first birth");
    let second = node.finish(
        &[shapes::cell_box(
            DVec3::ZERO,
            DVec3::new(0.03, 0.03, 0.003),
            FaceSurface::Natural,
        )
        .unwrap()],
        volume,
        table,
        &alloys,
    );
    assert!(second.is_none(), "a second finish() is an explicit no-op");
    assert_eq!(node.pool().mass(), pool_after, "pool mass unchanged");
    assert_eq!(
        node.riser_mass_kg(),
        riser_after,
        "no second riser feed was booked"
    );
}

/// Item 8: a mould hotter than the pool creates no heat — the freeze
/// step's enthalpy floor must not jump the pool to the mould temperature.
#[test]
fn a_hotter_mould_adds_no_heat_through_the_floor() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let mut node = CastingNode::new(
        bronze_pool(0.2, 1350.0, 0.9, table),
        0.01,
        sand_effusivity(&d),
        1500.0,
        table,
        &alloys,
    )
    .expect("a node against a hot mould builds");
    let before = node.pool().temperature_k();
    let step = node.step(0.1, table, &alloys);
    assert!(
        (step.temperature_k - before).abs() < 1e-9,
        "temperature {} -> {} with a hotter mould (no heat from the floor clamp)",
        before,
        step.temperature_k
    );
    assert!(
        (node.pool().temperature_k() - before).abs() < 1e-9,
        "the pool bulk gained no heat"
    );
}

/// Item 9: merge_pour's contract — zero-mass merges produce no NaN
/// temperature and the return value matches the doc (true iff merged).
#[test]
fn merge_pour_zero_mass_contract() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let empty = |temp: f64| {
        LiquidPool::from_bulk(crate::items::Bulk {
            mass: 0.0,
            composition: vec![("copper_c11000".to_owned(), 1.0)],
            temperature: temp,
            specific_heat: 385.0,
            grain: 0.0,
            bulk_density: 8743.0,
            phase_fraction_solid: 0.0,
        })
    };
    // 0 + 0: nothing merges, nothing becomes NaN.
    let mut dst = empty(900.0);
    let merged = merge_pour(&mut dst, &empty(1200.0), table, &alloys);
    assert!(!merged, "0 + 0 pours nothing: false, per the contract");
    assert!(
        dst.temperature_k().is_finite() && (dst.temperature_k() - 900.0).abs() < 1e-9,
        "dst untouched, temperature {} (no NaN)",
        dst.temperature_k()
    );
    // Empty dst + real bronze: merges, lands on the bronze temperature.
    let src = bronze_pool(0.1, 1350.0, 0.9, table);
    let mut dst = empty(900.0);
    assert!(
        merge_pour(&mut dst, &src, table, &alloys),
        "an empty dst still receives a real pour"
    );
    assert!(
        dst.temperature_k().is_finite(),
        "merged temperature is finite: {}",
        dst.temperature_k()
    );
    assert!(
        (dst.temperature_k() - 1350.0).abs() < 1.0,
        "empty dst adopts the pour temperature: {}",
        dst.temperature_k()
    );
    assert!((dst.mass() - 0.1).abs() < 1e-12, "mass merged whole");
}

/// A pot lifted off the fire is as hot as its melt: it loses heat by its outside only, minutes
/// where a cold mould of the same clay takes seconds.
#[test]
fn a_hot_pot_keeps_its_melt_far_longer_than_a_cold_mould() {
    let d = densities();
    let (table, alloys) = (d.materials(), d.alloys().clone());
    let clay = d.material("fired_clay").expect("clay");
    let size = creeer_math::glam::DVec3::splat(0.09);
    let watts = |melt_k: f64| hot_vessel_loss_w(clay, size, melt_k, 293.15, 101_325.0, 9.81);
    assert!(watts(293.15).abs() < 1e-9, "as cool as the air: nothing");
    let w = watts(510.0);
    // By hand: 0.0486 m2 of about 9 W/(m2 K) film and 3.2 kW/m2 black-body shine.
    assert!((150.0..300.0).contains(&w), "{w} W at 510 K");
    let area = 6.0 * 0.074 * 0.074;
    let node = || {
        let tin = d.material("tin_white").expect("tin");
        let pool = LiquidPool::from_bulk(crate::items::Bulk::of(tin, 1.0, 510.0));
        CastingNode::new(
            pool,
            area,
            effusivity_of(clay, 293.15),
            293.15,
            table,
            &alloys,
        )
        .expect("it can freeze")
    };
    let (mut hot, mut cold) = (node(), node());
    for _ in 0..600 {
        let t = hot.pool().temperature_k();
        hot.give_up(watts(t), 293.15, 0.1, table, &alloys);
        cold.step(0.1, table, &alloys);
    }
    let (hot, cold) = (hot.pool().fraction_solid(), cold.pool().fraction_solid());
    assert!(
        hot < 0.25 && cold > 2.0 * hot,
        "after a minute: hot {hot}, cold {cold}"
    );
}
