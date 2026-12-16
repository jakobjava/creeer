//! The forge's raw matter in the creative kit (G3.2 R-B1): charcoal, unfired clay and leather
//! rows load from `data/kit.ron`, take their densities from the pack's engineering materials,
//! and pass the kit law (`Densities::make`). No made part is in the kit.

use crate::items::kit::{Densities, kit};
use crate::items::{Form, Item};
use creeer_data::Data;
use std::f64::consts::PI;

fn data() -> Data {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    Data::open(&root, &[]).unwrap()
}

/// The raw matter rows: (kit name, engineering material id).
const RAW: [(&str, &str); 3] = [
    ("charcoal lump", "charcoal"),
    ("clay lump", "clay_unfired"),
    ("leather hide", "leather"),
];

#[test]
fn the_forge_raw_matter_rows_load_from_the_kit() {
    let data = data();
    let rows = kit(&data).unwrap();
    for (name, material) in RAW {
        let row = rows
            .iter()
            .find(|k| k.name == name)
            .unwrap_or_else(|| panic!("{name}: no kit row"));
        assert_eq!(row.material, material, "{name}");
        assert_eq!(row.wall, 0.0, "{name}: raw matter holds nothing");
    }
}

#[test]
fn the_forge_raw_matter_takes_the_packs_densities_and_passes_the_kit_law() {
    let data = data();
    let densities = Densities::from_data(&data).unwrap();
    let rows = kit(&data).unwrap();
    for (name, material) in RAW {
        let row = rows.iter().find(|k| k.name == name).unwrap();
        // The pack's own row carries the density, and the kit law makes the item from it.
        assert!(densities.material(material).is_some(), "{material}: no row");
        let density = densities.of(material).unwrap();
        let item = densities
            .make(row)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let Item::Piece(piece, inside) = &item else {
            panic!("{name}: not a solid piece");
        };
        assert!(inside.is_empty(), "{name}: no contents");
        assert_eq!(piece.material, material, "{name}");
        assert!((piece.density - density).abs() < 1e-9, "{name}");
        // Mass is the form's volume times the pack's density.
        let volume = match piece.form {
            Form::Lump { size } => PI / 6.0 * size.x * size.y * size.z,
            Form::Block { size } => size.x * size.y * size.z,
            other => panic!("{name}: {other:?}"),
        };
        assert!((item.mass() - volume * density).abs() < 1e-9, "{name}");
    }
    // The densities as the pack states them (kg/m³).
    assert_eq!(densities.of("charcoal"), Some(350.0));
    assert_eq!(densities.of("clay_unfired"), Some(1600.0));
    assert_eq!(densities.of("leather"), Some(900.0));
}

#[test]
fn the_forge_raw_matter_masses_are_what_the_rows_say() {
    let data = data();
    let densities = Densities::from_data(&data).unwrap();
    let rows = kit(&data).unwrap();
    let mass = |n: &str| {
        let row = rows.iter().find(|k| k.name == n).unwrap();
        densities.make(row).unwrap().mass()
    };
    assert!(
        (mass("charcoal lump") - 0.05).abs() < 0.005,
        "{}",
        mass("charcoal lump")
    );
    assert!(
        (mass("clay lump") - 1.0).abs() < 0.05,
        "{}",
        mass("clay lump")
    );
    assert!(
        (mass("leather hide") - 2.16).abs() < 0.01,
        "{}",
        mass("leather hide")
    );
}
