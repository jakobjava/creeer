//! Unit tests for [`Bulk`] constructors backed by pack data.

use super::{Bulk, OUTDOOR_TEMP_K};
use crate::items::kit::Densities;
use creeer_data::Data;

fn densities() -> Densities {
    Densities::from_data(&Data::base()).expect("base pack densities")
}

#[test]
fn from_densities_reads_engineering_row_and_melting_phase() {
    let d = densities();
    let spruce = d.material("spruce_green").expect("spruce_green row");
    let chips = Bulk::from_densities_outdoor("spruce_green", 1.25, &d, 800.0)
        .expect("spruce_green bulk")
        .with_grain(0.03)
        .with_packing(0.35);
    assert_eq!(chips.composition, vec![("spruce_green".to_owned(), 1.0)]);
    assert_eq!(chips.mass, 1.25);
    assert_eq!(chips.temperature, OUTDOOR_TEMP_K);
    assert_eq!(chips.specific_heat, spruce.specific_heat.at(OUTDOOR_TEMP_K));
    assert_eq!(chips.grain, 0.03);
    assert!((chips.bulk_density - spruce.density * 0.35).abs() < 1e-12);
    assert_eq!(chips.phase_fraction_solid, 1.0);

    // Above liquidus, Bulk::from_densities yields molten matter via Bulk::of.
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let melt = bronze.melting.expect("bronze melts");
    let hot = Bulk::from_densities("bronze_sn10_cast", 0.5, melt.liquidus + 50.0, &d, 800.0)
        .expect("hot bronze bulk");
    assert_eq!(hot.phase_fraction_solid, 0.0);
    assert_eq!(
        hot.specific_heat,
        bronze.specific_heat.at(melt.liquidus + 50.0)
    );
}

#[test]
fn from_densities_reads_terrain_rock_density_without_inventing_a_row() {
    let d = densities();
    assert!(d.material("chert").is_none(), "chert is geology-only");
    let rock_rho = d.of("chert").expect("chert density");
    let grit = Bulk::from_densities_outdoor("chert", 0.25, &d, 800.0)
        .expect("chert grit")
        .with_grain(0.002)
        .with_packing(0.6);
    assert_eq!(grit.composition, vec![("chert".to_owned(), 1.0)]);
    assert_eq!(grit.specific_heat, 800.0);
    assert!((grit.bulk_density - rock_rho * 0.6).abs() < 1e-12);
    assert_eq!(grit.phase_fraction_solid, 1.0);
}

#[test]
fn bulk_constructors_refuse_unknown_and_invalid_inputs() {
    let d = densities();
    assert!(Bulk::from_densities("unobtainium", 1.0, OUTDOOR_TEMP_K, &d, 800.0).is_none());
    assert!(Bulk::from_densities("spruce_green", 0.0, OUTDOOR_TEMP_K, &d, 800.0).is_none());
    assert!(Bulk::from_densities("spruce_green", -0.1, OUTDOOR_TEMP_K, &d, 800.0).is_none());
    assert!(Bulk::from_densities("spruce_green", f64::NAN, OUTDOOR_TEMP_K, &d, 800.0).is_none());
    assert!(
        Bulk::from_densities("spruce_green", f64::INFINITY, OUTDOOR_TEMP_K, &d, 800.0).is_none()
    );
    assert!(Bulk::from_densities("spruce_green", 1.0, 0.0, &d, 800.0).is_none());
    assert!(Bulk::from_densities("chert", 1.0, OUTDOOR_TEMP_K, &d, 0.0).is_none());

    let comp = vec![("granite".to_owned(), 1.0)];
    assert!(Bulk::of_composition(&comp, 0.0, 2650.0, OUTDOOR_TEMP_K, 790.0, 0.0, 0.6).is_none());
    assert!(Bulk::of_composition(&comp, 1.0, 0.0, OUTDOOR_TEMP_K, 790.0, 0.0, 0.6).is_none());
    assert!(Bulk::of_composition(&comp, 1.0, 2650.0, OUTDOOR_TEMP_K, 790.0, 0.0, 0.0).is_none());
    assert!(Bulk::of_composition(&comp, 1.0, 2650.0, OUTDOOR_TEMP_K, 790.0, 0.0, 1.2).is_none());
    assert!(Bulk::of_composition(&comp, 1.0, 2650.0, OUTDOOR_TEMP_K, 790.0, -0.01, 0.6).is_none());
    let valid = Bulk::of_composition(&comp, 1.0, 2650.0, OUTDOOR_TEMP_K, 790.0, 0.01, 0.6)
        .expect("valid composition bulk");
    assert!((valid.bulk_density - 2650.0 * 0.6).abs() < 1e-12);
}

#[test]
fn with_packing_ignores_out_of_range_factors() {
    let d = densities();
    let row = d.material("granite").expect("granite row");
    let base = Bulk::of(row, 1.0, OUTDOOR_TEMP_K);
    assert_eq!(
        base.clone().with_packing(0.0).bulk_density,
        base.bulk_density
    );
    assert_eq!(
        base.clone().with_packing(-0.5).bulk_density,
        base.bulk_density
    );
    assert_eq!(
        base.clone().with_packing(1.5).bulk_density,
        base.bulk_density
    );
    assert_eq!(
        base.clone().with_packing(f64::NAN).bulk_density,
        base.bulk_density
    );
    assert!((base.with_packing(0.6).bulk_density - row.density * 0.6).abs() < 1e-12);
}
