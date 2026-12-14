//! The fluids as pack data: shipped parity beyond the tables, an invented fluid
//! convecting from its stated row alone (LAWS law 2), and loud rejection of rows
//! that do not state what their kind needs.

use crate::*;

const ATMOSPHERE: f64 = 101_325.0;
const G: f64 = 9.806_65;

fn near(x: f64, y: f64) -> bool {
    (x / y - 1.0).abs() < 1e-12
}

/// Shipped air outside its table, against the values the old code tables
/// produced (computed from them before the move): 50 K takes the below-table
/// Sutherland branch from the 100 K end point (cp held at the table's first
/// value), 1500 K the above-table Sutherland branch from the 1000 K end point
/// with cp on the hot table. Bit-identical data and arithmetic must reproduce
/// them to rounding.
#[test]
fn shipped_air_outside_its_table_is_unchanged() {
    let cold = Medium::air().at(50.0, ATMOSPHERE);
    assert!(
        near(cold.density, 7.059_695_279_996_267),
        "{}",
        cold.density
    );
    assert!(
        near(cold.viscosity, 3.297_357_065_696_161_5e-6),
        "{}",
        cold.viscosity
    );
    assert!(
        near(cold.conductivity, 0.003_978_866_673_907_811),
        "{}",
        cold.conductivity
    );
    assert_eq!(cold.specific_heat, 1032.0);
    assert_eq!(cold.expansion, 0.02);

    let hot = Medium::air().at(1500.0, ATMOSPHERE);
    assert!(
        near(hot.density, 0.235_323_175_999_875_57),
        "{}",
        hot.density
    );
    assert!(
        near(hot.viscosity, 5.375_983_845_789_891_4e-5),
        "{}",
        hot.viscosity
    );
    assert!(
        near(hot.conductivity, 0.086_368_155_202_466_25),
        "{}",
        hot.conductivity
    );
    assert_eq!(hot.specific_heat, 1210.0);
    assert!(near(hot.expansion, 1.0 / 1500.0), "{}", hot.expansion);
}

/// An invented gas and liquid, stated only in this test's RON, convect with
/// their stated numbers and no code change: interpolated properties at 300 K
/// are the rows' own, density follows the invented molar mass, and a still
/// sphere in either fluid conducts at Nu = 2, h = 2k/d with the row's k.
#[test]
fn invented_fluids_convect_from_their_rows() {
    let text = r#"
    [
        (
            id: "invented_gas",
            kind: Gas(
                molar_mass_kg_mol: 0.04,
                points: [(200.0, 100.0, 10.0, 900.0), (400.0, 200.0, 20.0, 950.0)],
                mu_scale: 1e-7,
                k_scale: 1e-3,
                sutherland_mu_s_k: 120.0,
                sutherland_k_s_k: 180.0,
                hot_cp_points: [(400.0, 950.0), (800.0, 1100.0)],
            ),
        ),
        (
            id: "invented_liquid",
            kind: Liquid(
                points: [
                    (280.0, 800.0, 2000.0, 2000.0, 500.0, 100.0),
                    (320.0, 800.0, 2000.0, 2000.0, 500.0, 100.0),
                ],
                mu_scale: 1e-6,
                k_scale: 1e-3,
                beta_scale: 1e-6,
            ),
        ),
    ]
    "#;
    let table = FluidTable::parse(text).expect("the invented fluids parse");
    let gas = table.medium("invented_gas").expect("the invented gas");
    let liquid = table
        .medium("invented_liquid")
        .expect("the invented liquid");
    assert_eq!(gas.id(), "invented_gas");
    assert_eq!(liquid.id(), "invented_liquid");

    // At 300 K the gas interpolates halfway: mu 150e-7 Pa s, k 0.015 W/(m K),
    // cp 925 J/(kg K); density from its own molar mass, not air's.
    let g = gas.at(300.0, ATMOSPHERE);
    assert!(near(g.viscosity, 150.0e-7), "{}", g.viscosity);
    assert!(near(g.conductivity, 0.015), "{}", g.conductivity);
    assert_eq!(g.specific_heat, 925.0);
    let rho = ATMOSPHERE * 0.04 / (8.314_462_618 * 300.0);
    assert!(near(g.density, rho), "{} vs {rho}", g.density);

    // The liquid states rho/cp/mu/k/beta flat: read back scaled as stated.
    let l = liquid.at(300.0, ATMOSPHERE);
    assert_eq!(
        (l.density, l.specific_heat, l.viscosity, l.conductivity),
        (800.0, 2000.0, 0.002, 0.5)
    );
    assert!(near(l.expansion, 0.0001), "{}", l.expansion);

    // A still sphere at the fluid's own temperature conducts into it (Nu = 2):
    // h = 2k/d from each row's k alone, no shipped-fluid number involved.
    let still = |medium: &Medium, k: f64| {
        let h = coefficient(medium, Shape::Sphere(0.1), 300.0, 300.0, ATMOSPHERE, 0.0, G);
        assert!(near(h, 2.0 * k / 0.1), "{h} vs {}", 2.0 * k / 0.1);
    };
    still(&gas, 0.015);
    still(&liquid, 0.5);
    // And natural convection from a warm plate in the invented liquid is its
    // own (far above the same plate in shipped air), from the row's numbers.
    let warm = coefficient(
        &liquid,
        Shape::VerticalPlate(0.1),
        310.0,
        300.0,
        ATMOSPHERE,
        0.0,
        G,
    );
    let in_air = coefficient(
        &Medium::air(),
        Shape::VerticalPlate(0.1),
        310.0,
        300.0,
        ATMOSPHERE,
        0.0,
        G,
    );
    assert!(warm > 10.0 * in_air, "{warm} vs {in_air}");
}

/// The pack path and the compiled-in path read the same shipped rows, in file
/// order, with the shipped medium handles naming them.
#[test]
fn reference_and_pack_read_the_same_fluids() {
    let shipped = FluidTable::reference();
    assert_eq!(
        shipped.ids().collect::<Vec<_>>(),
        ["air", "water"],
        "the shipped rows, in order"
    );
    assert_eq!(Medium::air().id(), "air");
    assert_eq!(Medium::water().id(), "water");
    let from_pack = FluidTable::from_data(&creeer_data::Data::base()).expect("the base pack");
    assert_eq!(from_pack, shipped);
    assert_eq!(from_pack, FluidTable::reference());
}

/// A row that does not state what its kind needs is a load error — never a
/// silent clamp or a defaulted constant.
#[test]
fn incomplete_fluid_rows_are_rejected() {
    let gas = |extra: &str| {
        format!(
            r#"[(id: "bad_gas", kind: Gas(molar_mass_kg_mol: 0.04,
                points: [(200.0, 100.0, 10.0, 900.0), (400.0, 200.0, 20.0, 950.0)],
                mu_scale: 1e-7, k_scale: 1e-3,
                sutherland_mu_s_k: 120.0, sutherland_k_s_k: 180.0, {extra}))]"#
        )
    };
    let cases: Vec<(&str, String)> = vec![
        // The hot specific-heat points are missing entirely (serde error).
        ("missing hot_cp_points", gas("")),
        // ... or stated empty (validation error).
        ("empty hot_cp_points", gas("hot_cp_points: [],")),
        // A negative Sutherland constant is no extrapolation rule.
        (
            "negative Sutherland S",
            gas("hot_cp_points: [(400.0, 950.0)],").replace("120.0", "-120.0"),
        ),
        // Temperatures must rise.
        (
            "points out of order",
            gas("hot_cp_points: [(400.0, 950.0)],").replace("(400.0, 200.0", "(150.0, 200.0"),
        ),
        // A zero scale would zero a property.
        (
            "zero mu_scale",
            gas("hot_cp_points: [(400.0, 950.0)],").replace("mu_scale: 1e-7", "mu_scale: 0.0"),
        ),
        // An unknown field is a typo, not data.
        (
            "unknown Gas field",
            gas("hot_cp_points: [(400.0, 950.0)], bogus: 1.0,"),
        ),
        // A liquid with no points states nothing.
        (
            "empty liquid points",
            r#"[(id: "bad_liquid", kind: Liquid(points: [], mu_scale: 1e-6,
                k_scale: 1e-3, beta_scale: 1e-6))]"#
                .to_owned(),
        ),
        // The same id twice in one file.
        (
            "duplicate id",
            r#"[(id: "twice", kind: Liquid(points: [(300.0, 800.0, 2000.0, 2.0, 0.5, 1.0)],
                mu_scale: 1e-6, k_scale: 1e-3, beta_scale: 1e-6)),
                (id: "twice", kind: Liquid(points: [(300.0, 800.0, 2000.0, 2.0, 0.5, 1.0)],
                mu_scale: 1e-6, k_scale: 1e-3, beta_scale: 1e-6))]"#
                .to_owned(),
        ),
    ];
    for (what, text) in cases {
        assert!(
            FluidTable::parse(&text).is_err(),
            "{what} must be rejected: {text}"
        );
    }
}
