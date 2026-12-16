//! Validator gates follow what a row claims, not its closed `Kind` enum
//! (Row 53, docs/plans/material-data-tasks.md): an anisotropic claim (a
//! perpendicular strength below the parallel one) must state its
//! across-grain modulus `e_perp` whatever the kind, an isotropic row may
//! omit it and takes `e_perp == e_par`, and a stated bast id is legitimate
//! when it names an existing row and the source row states the bark pair.
//! Rows are the shipped rows with one claim changed, so every other field
//! stays a shipped, valid value.

use crate::{Kind, MaterialTable};

fn shipped() -> String {
    include_str!("../../../data/materials/engineering.ron").to_owned()
}

/// The shipped `spruce_green` law with its `e_perp` line removed and the
/// two perpendicular strengths set as given (parallel strengths unchanged:
/// tension 61 MPa, compression 18.8 MPa).
fn spruce_green_without_e_perp(f_t_perp: &str, f_c_perp: &str) -> String {
    let from = "            e_perp: Some(\"0.9 GPa\"),\n            \
                f_t_par: \"61 MPa\", f_t_perp: \"0.5 MPa\", \
                f_c_par: \"18.8 MPa\", f_c_perp: \"1.8 MPa\",";
    let good = shipped();
    assert!(good.contains(from), "spruce_green law anchor moved");
    good.replacen(
        from,
        &format!(
            "            f_t_par: \"61 MPa\", f_t_perp: \"{f_t_perp}\", \
             f_c_par: \"18.8 MPa\", f_c_perp: \"{f_c_perp}\","
        ),
        1,
    )
}

/// A stated bast id must name a row that exists: a typo (`pine_bbark`) is
/// refused at load, but a non-Wood row (`tallow`, kind Ice) named by a
/// source that states the bark pair loads. (Replaces
/// `bark_material_must_name_a_wood_row` in `material_tests.rs`.)
#[test]
fn a_non_wood_bast_loads_when_the_source_states_bark() {
    let good = shipped();
    let typo = good.replacen(
        "bark_material: Some(\"pine_bast\")",
        "bark_material: Some(\"pine_bbark\")",
        1,
    );
    let err = MaterialTable::parse(&typo).unwrap_err();
    assert!(
        err.contains("pine_green") && err.contains("pine_bbark"),
        "pine_green/pine_bbark: {err}"
    );

    let non_wood = good.replacen(
        "bark_material: Some(\"birch_bast\")",
        "bark_material: Some(\"tallow\")",
        1,
    );
    let table = MaterialTable::parse(&non_wood).expect("non-wood bast loads");
    let source = table.get("birch_green").expect("birch_green present");
    // The source states the bark pair (the legitimacy the old Kind test
    // stood in for); the bast row itself need not be a Wood.
    assert!(source.law.bark_thickness.is_some());
    assert!(source.law.bark_separation.is_some());
    assert_eq!(source.bark_material.as_deref(), Some("tallow"));
    let bast = table.get("tallow").expect("tallow present");
    assert_eq!(bast.kind, Kind::Ice);
}

/// An isotropic row (perpendicular strengths equal to the parallel ones
/// throughout) may omit `e_perp` and takes `e_perp == e_par`, for a
/// non-Wood kind (steel, as shipped) and for a Wood kind (spruce_green
/// with its strengths made isotropic and its `e_perp` line removed; the
/// old gate refused every Wood omitting `e_perp`).
#[test]
fn an_isotropic_material_may_omit_e_perp() {
    let table = MaterialTable::parse(&shipped()).expect("shipped table parses");
    let steel = table.get("steel_s235").expect("steel_s235 present");
    assert_eq!(steel.law.e_perp, steel.law.e_par);

    let isotropic_wood = MaterialTable::parse(&spruce_green_without_e_perp("61 MPa", "18.8 MPa"))
        .expect("isotropic wood without e_perp loads");
    let spruce = isotropic_wood
        .get("spruce_green")
        .expect("spruce_green present");
    assert_eq!(spruce.kind, Kind::Wood);
    assert_eq!(spruce.law.f_t_perp, spruce.law.f_t_par);
    assert_eq!(spruce.law.f_c_perp, spruce.law.f_c_par);
    assert_eq!(spruce.law.e_perp, spruce.law.e_par);
}

/// An anisotropic claim without `e_perp` is refused for every kind: for a
/// Wood on either strength alone (tension-only, then compression-only),
/// and for a non-Wood on either strength alone (steel_s235, isotropic as
/// shipped, with one perpendicular strength dropped below the parallel).
/// The retained anisotropic-with-`e_perp` rows (every shipped Wood, and
/// the shipped non-Wood `hand`) load as shipped.
#[test]
fn an_anisotropic_row_without_e_perp_is_refused_for_any_kind() {
    for (label, text, id) in [
        (
            "wood, tension only",
            spruce_green_without_e_perp("0.5 MPa", "18.8 MPa"),
            "spruce_green",
        ),
        (
            "wood, compression only",
            spruce_green_without_e_perp("61 MPa", "1.8 MPa"),
            "spruce_green",
        ),
        (
            "non-wood, tension only",
            shipped().replacen(
                "f_t_par: \"360 MPa\", f_t_perp: \"360 MPa\"",
                "f_t_par: \"360 MPa\", f_t_perp: \"100 MPa\"",
                1,
            ),
            "steel_s235",
        ),
        (
            "non-wood, compression only",
            shipped().replacen(
                "f_c_par: \"360 MPa\", f_c_perp: \"360 MPa\"",
                "f_c_par: \"360 MPa\", f_c_perp: \"100 MPa\"",
                1,
            ),
            "steel_s235",
        ),
    ] {
        let err = MaterialTable::parse(&text).unwrap_err();
        assert!(err.contains(id) && err.contains("e_perp"), "{label}: {err}");
    }

    // Anisotropic with `e_perp` stated loads, Wood and non-Wood alike.
    let table = MaterialTable::parse(&shipped()).expect("shipped table parses");
    let spruce = table.get("spruce_green").expect("spruce_green present");
    assert!(spruce.law.f_t_perp < spruce.law.f_t_par);
    let spruce_e_perp = spruce.law.e_perp.expect("spruce_green e_perp stated");
    assert!(
        (spruce_e_perp / 0.9e9 - 1.0).abs() < 1e-9,
        "{spruce_e_perp}"
    );
    let hand = table.get("hand").expect("hand present");
    assert_ne!(hand.kind, Kind::Wood);
    assert!(hand.law.f_t_perp < hand.law.f_t_par);
    let hand_e_perp = hand.law.e_perp.expect("hand e_perp stated");
    assert!((hand_e_perp / 0.05e9 - 1.0).abs() < 1e-9, "{hand_e_perp}");
}

/// Value-preservation pin (lead decision 1): the shipped `leather` row
/// is anisotropic so it now states `e_perp` explicitly — at exactly the
/// fallback value it loaded with before (its `e_par`, 0.25 GPa), so no
/// shipped value changes.
#[test]
fn the_shipped_leather_row_loads_with_the_fallback_e_perp_value() {
    let table = MaterialTable::parse(&shipped()).expect("shipped table parses");
    let leather = table.get("leather").expect("leather present");
    assert_eq!(leather.kind, Kind::Hide);
    assert!(leather.law.f_t_perp < leather.law.f_t_par);
    assert!(leather.law.f_c_perp < leather.law.f_c_par);
    let e_perp = leather.law.e_perp.expect("leather e_perp stated");
    assert!(
        (e_perp / 0.25e9 - 1.0).abs() < 1e-9,
        "leather e_perp {e_perp} != 0.25 GPa"
    );
    assert_eq!(leather.law.e_perp, leather.law.e_par);
}
