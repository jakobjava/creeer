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
