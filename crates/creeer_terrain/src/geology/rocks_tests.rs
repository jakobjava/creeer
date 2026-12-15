//! Rock-row schema tests (moved out of `rocks.rs` at the 400-line gate, T08).

use super::*;

const MINERALS: &str =
    r#"[(name: "quartz", formula: "SiO2", density: "2650 kg/m^3", hardness: "11.5 GPa")]"#;

fn rock(surface: &str) -> String {
    format!(
        r##"[(name: "test rock", color: "#888888", porosity: 0.01, strength: Some("100 MPa"), {surface} minerals: [("quartz", 1.0)])]"##
    )
}

/// A loose-ground row stating the given soil-spring fields (T08).
fn loose(spring: &str) -> String {
    format!(
        r##"[(name: "test soil", color: "#888888", porosity: 0.4, cohesion: Some("10 kPa"), friction: Some(30.0), surface_modulus: "20 MPa", surface_poisson: 0.3, {spring} minerals: [("quartz", 1.0)])]"##
    )
}

#[test]
fn surface_fields_are_required_and_checked() {
    let good = rock(r#"surface_modulus: "40 GPa", surface_poisson: 0.27,"#);
    let table = RockTable::parse(MINERALS, &good).expect("the row states its surface");
    let parsed = &table.rocks[0];
    assert!((parsed.surface_modulus - 40.0e9).abs() < 1.0);
    assert!((parsed.surface_poisson - 0.27).abs() < 1e-12);
    // Missing either field is a load error, never a default (LAWS law 2).
    for row in [
        rock(""),
        rock(r#"surface_modulus: "40 GPa","#),
        rock(r#"surface_poisson: 0.27,"#),
    ] {
        assert!(RockTable::parse(MINERALS, &row).is_err(), "{row}");
    }
    // Values outside the physical range are refused.
    for bad in [
        r#"surface_modulus: "0 Pa", surface_poisson: 0.27,"#,
        r#"surface_modulus: "40 GPa", surface_poisson: 0.5,"#,
        r#"surface_modulus: "40 GPa", surface_poisson: 0.0,"#,
        r#"surface_modulus: "40 GPa", surface_poisson: -0.1,"#,
    ] {
        assert!(RockTable::parse(MINERALS, &rock(bad)).is_err(), "{bad}");
    }
}

/// A loose row's three soil-spring numbers (T08): stated values are carried,
/// a missing or non-positive one names the row and field on load (never a
/// code default), and a solid row stating them is dead data, refused.
#[test]
fn loose_soil_spring_fields_are_required_and_checked() {
    let good = loose(
        "ultimate_slip_share: Some(0.03), soil_damping: Some(0.09), soil_interaction: Some(1.0),",
    );
    let table = RockTable::parse(MINERALS, &good).expect("the loose row states its springs");
    let parsed = &table.rocks[0];
    assert_eq!(parsed.ultimate_slip_share, Some(0.03));
    assert_eq!(parsed.soil_damping, Some(0.09));
    assert_eq!(parsed.soil_interaction, Some(1.0));
    // A solid row carries none of them.
    let solid = rock(r#"surface_modulus: "40 GPa", surface_poisson: 0.27,"#);
    let solid = RockTable::parse(MINERALS, &solid).expect("the solid row parses");
    assert_eq!(solid.rocks[0].ultimate_slip_share, None);
    assert_eq!(solid.rocks[0].soil_damping, None);
    assert_eq!(solid.rocks[0].soil_interaction, None);

    // Missing any one of the three is refused, naming the row and the field.
    for (row, field) in [
        (
            loose("soil_damping: Some(0.09), soil_interaction: Some(1.0),"),
            "ultimate_slip_share",
        ),
        (
            loose("ultimate_slip_share: Some(0.03), soil_interaction: Some(1.0),"),
            "soil_damping",
        ),
        (
            loose("ultimate_slip_share: Some(0.03), soil_damping: Some(0.09),"),
            "soil_interaction",
        ),
        (loose(""), "ultimate_slip_share"),
    ] {
        let err = RockTable::parse(MINERALS, &row).expect_err(&row).0;
        assert!(err.contains("test soil") && err.contains(field), "{err}");
    }
    // Zero or negative values are refused on each field.
    for row in [
        loose(
            "ultimate_slip_share: Some(0.0), soil_damping: Some(0.09), soil_interaction: Some(1.0),",
        ),
        loose(
            "ultimate_slip_share: Some(0.03), soil_damping: Some(-0.09), soil_interaction: Some(1.0),",
        ),
        loose(
            "ultimate_slip_share: Some(0.03), soil_damping: Some(0.09), soil_interaction: Some(0.0),",
        ),
    ] {
        assert!(RockTable::parse(MINERALS, &row).is_err(), "{row}");
    }
    // A solid row stating spring data is refused.
    let stated = rock(
        r#"surface_modulus: "40 GPa", surface_poisson: 0.27, ultimate_slip_share: Some(0.1),"#,
    );
    let err = RockTable::parse(MINERALS, &stated).expect_err(&stated).0;
    assert!(err.contains("test rock") && err.contains("loose"), "{err}");
}

/// Audit M3 (loader half): a friction angle at or past 55 degrees is refused,
/// naming the row and the 0-55 degree range — near 90 degrees the bearing
/// factors overflow to NaN/infinity in the post springs. Just inside loads.
#[test]
fn a_post_in_a_near_vertical_friction_soil_is_refused() {
    let loose_friction = |deg: f64| {
        format!(
            r##"[(name: "test soil", color: "#888888", porosity: 0.4, cohesion: Some("10 kPa"), friction: Some({deg}), surface_modulus: "20 MPa", surface_poisson: 0.3, ultimate_slip_share: Some(0.1), soil_damping: Some(0.02), soil_interaction: Some(2.0), minerals: [("quartz", 1.0)])]"##
        )
    };
    for deg in [89.9, 55.0] {
        let err = RockTable::parse(MINERALS, &loose_friction(deg))
            .expect_err(&format!("{deg} degrees must be refused"))
            .0;
        assert!(
            err.contains("test soil") && err.contains("55"),
            "{deg} degrees: {err}"
        );
    }
    let admitted = RockTable::parse(MINERALS, &loose_friction(54.0)).expect("54 degrees loads");
    let Strength::Loose { friction, .. } = admitted.rocks[0].strength else {
        panic!("the row is loose ground");
    };
    assert!((friction - 54.0f64.to_radians()).abs() < 1e-12);
}

/// Audit m4 item 1: a rock listing the same graded mineral twice would sum
/// its share twice in `composition()` (100 % of one mineral at any grade —
/// element mass from nothing, LAWS 3). Refused at load, naming rock/mineral.
#[test]
fn duplicate_graded_minerals_are_refused() {
    let minerals = r#"[(name: "alpha", formula: "SiO2", density: "2650 kg/m^3", hardness: "11.5 GPa"), (name: "beta", formula: "CaCO3", density: "2710 kg/m^3", hardness: "9 GPa")]"#;
    let row = |graded: &str| {
        format!(
            r##"[(name: "test rock", color: "#888888", porosity: 0.01, strength: Some("100 MPa"), surface_modulus: "40 GPa", surface_poisson: 0.27, graded: [{graded}], minerals: [("alpha", 0.5), ("beta", 0.5)])]"##
        )
    };
    for good in [r#""alpha""#, r#""alpha", "beta""#] {
        assert!(RockTable::parse(minerals, &row(good)).is_ok(), "{good}");
    }
    let err = RockTable::parse(minerals, &row(r#""alpha", "alpha""#))
        .expect_err("a repeated graded mineral must be refused")
        .0;
    assert!(
        err.contains("test rock") && err.contains("alpha") && err.contains("repeated"),
        "{err}"
    );
}

/// Audit m4 item 2: grain (m) and fracture energy (J/m²) drive breaking
/// physics, so zero, negative or infinite values are refused at load,
/// naming the rock and the field. ("1e400" parses to +inf; a literal NaN
/// token is already refused by the unit parser.) Absent pair and a valid
/// positive pair (granite's shipped values) still load.
#[test]
fn non_positive_breaks_are_refused() {
    fn row(grain: Option<&str>, fracture: Option<&str>) -> String {
        let g = grain.map_or_else(String::new, |v| format!(r#"grain: Some("{v}"), "#));
        let e = fracture.map_or_else(String::new, |v| {
            format!(r#"fracture_energy: Some("{v}"), "#)
        });
        rock(&format!(
            r#"surface_modulus: "40 GPa", surface_poisson: 0.27, {g}{e}"#
        ))
    }
    for bad in ["0 mm", "-1 mm", "1e400 mm"] {
        let err = RockTable::parse(MINERALS, &row(Some(bad), Some("45 J/m^2")))
            .expect_err(&format!("grain {bad} must be refused"))
            .0;
        assert!(
            err.contains("test rock") && err.contains("grain"),
            "{bad}: {err}"
        );
    }
    for bad in ["0 J/m^2", "-1 J/m^2", "1e400 J/m^2"] {
        let err = RockTable::parse(MINERALS, &row(Some("3 mm"), Some(bad)))
            .expect_err(&format!("fracture energy {bad} must be refused"))
            .0;
        assert!(
            err.contains("test rock") && err.contains("fracture"),
            "{bad}: {err}"
        );
    }
    for bad_row in [
        row(Some("NaN mm"), Some("45 J/m^2")),
        row(Some("3 mm"), Some("NaN J/m^2")),
    ] {
        assert!(RockTable::parse(MINERALS, &bad_row).is_err(), "{bad_row}");
    }
    let absent = RockTable::parse(MINERALS, &row(None, None)).expect("no breaks pair loads");
    assert_eq!(absent.rocks[0].breaks, None);
    let valid = RockTable::parse(MINERALS, &row(Some("3 mm"), Some("45 J/m^2")))
        .expect("a valid breaks pair loads");
    let breaks = valid.rocks[0].breaks.expect("the pair is carried");
    assert!((breaks.grain - 0.003).abs() < 1e-12, "{}", breaks.grain);
    assert!(
        (breaks.fracture_energy - 45.0).abs() < 1e-9,
        "{}",
        breaks.fracture_energy
    );
}

/// Audit m4 item 2 (hardness half): +inf hardness ("1e400 GPa" parses to
/// +inf) passed the old `is_nan() || <= 0` check. Hardness must be positive
/// and finite, like density already is.
#[test]
fn infinite_hardness_is_refused() {
    let good_rock = rock(r#"surface_modulus: "40 GPa", surface_poisson: 0.27,"#);
    assert!(RockTable::parse(MINERALS, &good_rock).is_ok());
    for bad in ["0 GPa", "-1 GPa", "1e400 GPa"] {
        let minerals = format!(
            r#"[(name: "quartz", formula: "SiO2", density: "2650 kg/m^3", hardness: "{bad}")]"#
        );
        let err = RockTable::parse(&minerals, &good_rock)
            .expect_err(&format!("hardness {bad} must be refused"))
            .0;
        assert!(
            err.contains("quartz") && err.contains("hardness"),
            "{bad}: {err}"
        );
    }
}
